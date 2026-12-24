//! Derive macros for exposing Rust structs to QML as `qmlrs::QObject`s.

use std::collections::HashSet;

use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{
    parse_macro_input, parse_quote, Attribute, Data, DeriveInput, Error, Fields, Ident, LitStr,
    Token, Type, Visibility,
};

/// Derive `qmlrs::QObject` for a struct with named fields.
///
/// Every field is exposed to QML as a writable property unless it is annotated
/// with `#[qobject(readonly)]` or `#[qobject(skip)]`. Supported struct-level
/// attributes:
///
/// - `#[qobject(name = "TypeName")]` sets the type name reported to QML
///   (defaults to the Rust identifier).
/// - `#[qobject(methods(method, other = "qmlName"))]` exposes inherent methods
///   whose signature matches `QObject::invoke`.
///
/// Supported field-level attributes:
///
/// - `#[qobject(name = "propertyName")]` renames a property.
/// - `#[qobject(readonly)]` rejects writes from QML.
/// - `#[qobject(skip)]` leaves a field out of the QML interface.
/// - `#[qobject(handle = "propertyName")]` exposes a field such as
///   `Rc<RefCell<T>>` (where `T: ListModel`) as a `ModelHandle` property under
///   the given name and generates a `mark_<property>_changed` method that sets
///   its bit.
/// - `#[qobject(object = "propertyName")]` exposes a nested `QObject` field
///   (`Rc<RefCell<T>>`, `T: QObject`) as a read-only QML object and generates a
///   `set_<field>` setter for replacing the nested object from Rust.
/// - `#[qobject(changed_properties)]` marks the private unsigned integer field
///   used as a change bitmask. Exactly one such field is required whenever the
///   struct has a writable, object, or handle property; by convention it is `changes: u32`
///   (`u64` is available if more than 32 writable properties are needed).
/// - `#[qobject(property(...))]` is accepted as an explicit form of the above.
///
/// For every writable property the macro generates an `#[inline]` setter named
/// `set_<field>`. The setter assigns the field and sets the corresponding
/// `changed_properties` bit. Rust code must use these setters instead of
/// assigning the field directly, otherwise the engine cannot invalidate the
/// bindings that read the property.
#[proc_macro_derive(QObject, attributes(qobject))]
pub fn derive_qobject(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match expand(input) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

#[derive(Default)]
struct Config {
    type_name: Option<LitStr>,
    methods: Vec<Method>,
}

struct Method {
    rust: Ident,
    qml: LitStr,
}

struct Property {
    ident: Ident,
    qml_name: LitStr,
    ty: Type,
    readonly: bool,
    handle: bool,
    object: bool,
    bit: usize,
}

impl Property {
    fn writable(&self) -> bool {
        !self.handle && !self.object && !self.readonly
    }

    fn settable(&self) -> bool {
        self.writable() || self.object
    }

    fn tracked(&self) -> bool {
        self.handle || self.object || !self.readonly
    }
}

struct ChangesField {
    ident: Ident,
    bits: usize,
}

#[derive(Default)]
struct FieldConfig {
    name: Option<LitStr>,
    readonly: bool,
    skip: bool,
    changed_properties: bool,
    handle: Option<LitStr>,
    object: bool,
    object_name: Option<LitStr>,
}

fn expand(input: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    if let Some(lifetime) = input.generics.lifetimes().next() {
        return Err(Error::new_spanned(
            lifetime,
            "QObject cannot be derived for types with lifetime parameters",
        ));
    }

    let config = parse_struct_attrs(&input.attrs)?;
    let fields = match input.data {
        Data::Struct(data) => match data.fields {
            Fields::Named(fields) => Some(fields.named),
            Fields::Unit => None,
            _ => {
                return Err(Error::new_spanned(
                    input.ident,
                    "QObject can only be derived for structs with named fields",
                ))
            }
        },
        _ => {
            return Err(Error::new_spanned(
                input.ident,
                "QObject can only be derived for structs",
            ))
        }
    };

    let mut properties = Vec::new();
    let mut property_names = HashSet::new();
    let mut changes: Option<ChangesField> = None;
    if let Some(fields) = fields {
        for field in fields {
            let ident = field.ident.expect("named fields always have an identifier");
            let field_config = parse_field_attrs(&field.attrs)?;
            if field_config.changed_properties {
                if field_config.skip
                    || field_config.readonly
                    || field_config.name.is_some()
                    || field_config.handle.is_some()
                    || field_config.object
                {
                    return Err(Error::new_spanned(
                        &ident,
                        "a changed_properties field cannot be renamed, skipped, readonly, a handle, or an object",
                    ));
                }
                if !matches!(field.vis, Visibility::Inherited) {
                    return Err(Error::new_spanned(
                        &field.vis,
                        "a changed_properties field must be private",
                    ));
                }
                if changes.is_some() {
                    return Err(Error::new_spanned(
                        &ident,
                        "only one changed_properties field is allowed",
                    ));
                }
                let bits = unsigned_int_bits(&field.ty).ok_or_else(|| {
                    Error::new_spanned(
                        &field.ty,
                        "a changed_properties field must have an unsigned integer type",
                    )
                })?;
                changes = Some(ChangesField { ident, bits });
                continue;
            }
            if field_config.skip {
                continue;
            }
            let handle = field_config.handle.is_some();
            if handle
                && (field_config.readonly || field_config.name.is_some() || field_config.object)
            {
                return Err(Error::new_spanned(
                    &ident,
                    "a handle field cannot be renamed, readonly, or also an object; use handle = \"propertyName\"",
                ));
            }
            if field_config.object
                && (field_config.readonly || field_config.name.is_some() || field_config.skip)
            {
                return Err(Error::new_spanned(
                    &ident,
                    "an object field cannot be renamed, readonly, or skipped; use object = \"propertyName\"",
                ));
            }
            let object = field_config.object;
            let qml_name = field_config
                .handle
                .or(field_config.object_name)
                .or(field_config.name)
                .unwrap_or_else(|| LitStr::new(&to_camel_case(&ident.to_string()), ident.span()));
            if !property_names.insert(qml_name.value()) {
                return Err(Error::new_spanned(
                    &qml_name,
                    format!("duplicate QML property '{}'", qml_name.value()),
                ));
            }
            properties.push(Property {
                ident,
                qml_name,
                ty: field.ty,
                readonly: field_config.readonly,
                handle,
                object,
                bit: 0,
            });
        }
    }

    let mut method_names = HashSet::new();
    for method in &config.methods {
        if !method_names.insert(method.qml.value()) {
            return Err(Error::new_spanned(
                &method.qml,
                format!("duplicate QML method '{}'", method.qml.value()),
            ));
        }
    }

    let mut next_bit = 0usize;
    for property in &mut properties {
        if property.tracked() {
            property.bit = next_bit;
            next_bit += 1;
        }
    }
    let tracked_count = next_bit;
    match &changes {
        Some(changes) => {
            if tracked_count > changes.bits {
                return Err(Error::new_spanned(
                    &input.ident,
                    format!(
                        "changed_properties bitmask has {} bits but {} tracked QML properties were declared",
                        changes.bits, tracked_count
                    ),
                ));
            }
        }
        None => {
            if tracked_count > 0 {
                return Err(Error::new_spanned(
                    &input.ident,
                    "QObject structs with writable, object, or handle properties must declare exactly one private field annotated with #[qobject(changed_properties)] (for example `changes: u32`)",
                ));
            }
        }
    }
    let changes_ident = changes.as_ref().map(|changes| changes.ident.clone());

    let type_name = config
        .type_name
        .unwrap_or_else(|| LitStr::new(&input.ident.to_string(), input.ident.span()));

    let mut generics = input.generics.clone();
    {
        let type_params: Vec<Ident> = generics
            .type_params()
            .map(|param| param.ident.clone())
            .collect();
        let where_clause = generics.make_where_clause();
        for param in type_params {
            where_clause.predicates.push(parse_quote!(#param: 'static));
        }
        for property in &properties {
            let ty = &property.ty;
            if property.handle || property.object {
                where_clause
                    .predicates
                    .push(parse_quote!(#ty: ::core::clone::Clone));
                continue;
            }
            where_clause.predicates.push(
                parse_quote!(#ty: ::core::clone::Clone + ::core::convert::Into<::qmlrs::Value>),
            );
            if property.writable() {
                where_clause
                    .predicates
                    .push(parse_quote!(#ty: ::qmlrs::FromValue));
            }
        }
    }

    let property_name_list = properties.iter().map(|property| &property.qml_name);
    let property_names_body = if properties.is_empty() {
        quote!(::std::vec::Vec::new())
    } else {
        quote!(::std::vec![#(#property_name_list),*])
    };

    let get_property_body = if properties.is_empty() {
        quote! {
            fn get_property(&self, _name: &str) -> ::core::option::Option<::qmlrs::Value> {
                ::core::option::Option::None
            }
        }
    } else {
        let get_arms = properties.iter().map(|property| {
            let qml_name = &property.qml_name;
            let ident = &property.ident;
            if property.handle {
                quote! {
                    #qml_name => ::core::option::Option::Some(::qmlrs::Value::Model(
                        ::qmlrs::ModelHandle::from_model(::core::clone::Clone::clone(&self.#ident)),
                    )),
                }
            } else if property.object {
                quote! {
                    #qml_name => ::core::option::Option::Some(::qmlrs::Value::ObjectRef(
                        ::qmlrs::QObjectRef::new(::core::clone::Clone::clone(&self.#ident)),
                    )),
                }
            } else {
                quote! {
                    #qml_name => ::core::option::Option::Some(::qmlrs::Value::from(
                        ::core::clone::Clone::clone(&self.#ident),
                    )),
                }
            }
        });
        quote! {
            fn get_property(&self, name: &str) -> ::core::option::Option<::qmlrs::Value> {
                match name {
                    #(#get_arms)*
                    _ => ::core::option::Option::None,
                }
            }
        }
    };

    let writable_properties: Vec<&Property> = properties
        .iter()
        .filter(|property| property.writable())
        .collect();
    let tracked_properties: Vec<&Property> = properties
        .iter()
        .filter(|property| property.tracked())
        .collect();
    let set_property_body = if writable_properties.is_empty() {
        quote! {
            fn set_property(
                &mut self,
                _name: &str,
                _value: ::qmlrs::Value,
            ) -> bool {
                false
            }
        }
    } else {
        let set_arms = writable_properties.iter().map(|property| {
            let qml_name = &property.qml_name;
            let ty = &property.ty;
            let setter = setter_ident(&property.ident);
            quote! {
                #qml_name => match <#ty as ::qmlrs::FromValue>::from_value(value) {
                    ::core::option::Option::Some(converted) => {
                        self.#setter(converted);
                        true
                    }
                    ::core::option::Option::None => false,
                },
            }
        });
        quote! {
            fn set_property(
                &mut self,
                name: &str,
                value: ::qmlrs::Value,
            ) -> bool {
                match name {
                    #(#set_arms)*
                    _ => false,
                }
            }
        }
    };

    let method_name_list = config.methods.iter().map(|method| &method.qml);
    let method_names_body = if config.methods.is_empty() {
        quote!(::std::vec::Vec::new())
    } else {
        quote!(::std::vec![#(#method_name_list),*])
    };

    let invoke_body = if config.methods.is_empty() {
        quote! {
            fn invoke(
                &mut self,
                method: &str,
                _args: &[::qmlrs::Value],
            ) -> ::core::result::Result<::qmlrs::Value, ::std::string::String> {
                ::core::result::Result::Err(::std::format!(
                    "unknown method '{method}'"
                ))
            }
        }
    } else {
        let invoke_arms = config.methods.iter().map(|method| {
            let qml_name = &method.qml;
            let rust_name = &method.rust;
            quote!(#qml_name => self.#rust_name(args),)
        });
        quote! {
            fn invoke(
                &mut self,
                method: &str,
                args: &[::qmlrs::Value],
            ) -> ::core::result::Result<::qmlrs::Value, ::std::string::String> {
                match method {
                    #(#invoke_arms)*
                    _ => ::core::result::Result::Err(::std::format!(
                        "unknown method '{method}'"
                    )),
                }
            }
        }
    };

    let take_changed_properties = match &changes_ident {
        Some(changes_ident) if !tracked_properties.is_empty() => {
            let checks = tracked_properties.iter().map(|property| {
                let bit = property.bit;
                let qml_name = &property.qml_name;
                quote! {
                    if (self.#changes_ident & (1 << #bit)) != 0 {
                        changed.push(#qml_name);
                    }
                }
            });
            quote! {
                fn take_changed_properties(&mut self) -> ::std::vec::Vec<&'static str> {
                    let mut changed = ::std::vec::Vec::new();
                    #(#checks)*
                    self.#changes_ident = 0;
                    changed
                }
            }
        }
        Some(changes_ident) => {
            quote! {
                fn take_changed_properties(&mut self) -> ::std::vec::Vec<&'static str> {
                    self.#changes_ident = 0;
                    ::std::vec::Vec::new()
                }
            }
        }
        None => {
            quote! {
                fn take_changed_properties(&mut self) -> ::std::vec::Vec<&'static str> {
                    ::std::vec::Vec::new()
                }
            }
        }
    };

    let ident = &input.ident;
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();

    let mut inherent_methods = Vec::new();
    if properties
        .iter()
        .any(|property| property.settable() || property.handle)
    {
        let changes_ident = changes_ident
            .as_ref()
            .expect("validated: writable, object, and handle properties require a changes field");
        for property in properties.iter().filter(|property| property.settable()) {
            let field_ident = &property.ident;
            let setter = setter_ident(field_ident);
            let ty = &property.ty;
            let bit = property.bit;
            let doc = LitStr::new(
                &format!(
                    "Sets the QML property `{}` and marks it changed so the engine invalidates bindings. \
                     Rust code must use this setter instead of assigning the field directly.",
                    property.qml_name.value()
                ),
                field_ident.span(),
            );
            inherent_methods.push(quote! {
                #[doc = #doc]
                #[inline]
                pub fn #setter(&mut self, value: #ty) {
                    self.#field_ident = value;
                    self.#changes_ident |= 1 << #bit;
                }
            });
        }
        for property in properties.iter().filter(|property| property.handle) {
            let method = mark_ident(&property.qml_name.value(), property.ident.span());
            let bit = property.bit;
            let doc = LitStr::new(
                &format!(
                    "Marks the handled QML property `{}` as changed so the engine invalidates bindings.",
                    property.qml_name.value()
                ),
                property.ident.span(),
            );
            inherent_methods.push(quote! {
                #[doc = #doc]
                #[inline]
                pub fn #method(&mut self) {
                    self.#changes_ident |= 1 << #bit;
                }
            });
        }
    }
    let setters = if inherent_methods.is_empty() {
        quote!()
    } else {
        quote! {
            impl #impl_generics #ident #ty_generics #where_clause {
                #(#inherent_methods)*
            }
        }
    };

    Ok(quote! {
        #setters

        impl #impl_generics ::qmlrs::QObject for #ident #ty_generics #where_clause {
            fn type_name(&self) -> &'static str {
                #type_name
            }

            fn property_names(&self) -> ::std::vec::Vec<&'static str> {
                #property_names_body
            }

            #get_property_body

            #set_property_body

            fn method_names(&self) -> ::std::vec::Vec<&'static str> {
                #method_names_body
            }

            #invoke_body

            #take_changed_properties
        }
    })
}

fn setter_ident(ident: &Ident) -> Ident {
    let name = ident.to_string();
    let name = name.strip_prefix("r#").unwrap_or(&name);
    format_ident!("set_{}", name, span = ident.span())
}

fn to_camel_case(name: &str) -> String {
    let name = name.strip_prefix("r#").unwrap_or(name);
    let mut result = String::with_capacity(name.len());
    let mut capitalize = false;
    for ch in name.chars() {
        if ch == '_' {
            capitalize = true;
        } else if capitalize {
            result.extend(ch.to_uppercase());
            capitalize = false;
        } else {
            result.push(ch);
        }
    }
    result
}

fn mark_ident(qml_name: &str, span: proc_macro2::Span) -> Ident {
    let mut snake = String::new();
    for (index, ch) in qml_name.chars().enumerate() {
        if ch.is_uppercase() {
            if index > 0 && !snake.ends_with('_') {
                snake.push('_');
            }
            snake.extend(ch.to_lowercase());
        } else if ch == '-' || ch == '.' {
            snake.push('_');
        } else {
            snake.push(ch);
        }
    }
    format_ident!("mark_{}_changed", snake, span = span)
}

fn unsigned_int_bits(ty: &Type) -> Option<usize> {
    let Type::Path(path) = ty else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    let segment = path.path.segments.last()?;
    if !segment.arguments.is_empty() {
        return None;
    }
    match segment.ident.to_string().as_str() {
        "u8" => Some(8),
        "u16" => Some(16),
        "u32" => Some(32),
        "u64" => Some(64),
        "u128" => Some(128),
        "usize" => Some(usize::BITS as usize),
        _ => None,
    }
}

fn parse_struct_attrs(attrs: &[Attribute]) -> syn::Result<Config> {
    let mut config = Config::default();
    for attr in attrs {
        if !attr.path().is_ident("qobject") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("name") || meta.path.is_ident("type_name") {
                let name: LitStr = meta.value()?.parse()?;
                config.type_name = Some(name);
                Ok(())
            } else if meta.path.is_ident("methods") {
                meta.parse_nested_meta(|inner| {
                    let rust = inner
                        .path
                        .get_ident()
                        .cloned()
                        .ok_or_else(|| inner.error("expected a Rust method name"))?;
                    let qml = if inner.input.peek(Token![=]) {
                        inner.value()?.parse()?
                    } else {
                        LitStr::new(&to_camel_case(&rust.to_string()), rust.span())
                    };
                    config.methods.push(Method { rust, qml });
                    Ok(())
                })
            } else {
                Err(meta.error("unknown qobject attribute"))
            }
        })?;
    }
    Ok(config)
}

fn parse_field_attrs(attrs: &[Attribute]) -> syn::Result<FieldConfig> {
    let mut config = FieldConfig::default();
    for attr in attrs {
        if !attr.path().is_ident("qobject") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("skip") {
                config.skip = true;
                Ok(())
            } else if meta.path.is_ident("readonly") {
                config.readonly = true;
                Ok(())
            } else if meta.path.is_ident("changed_properties") {
                config.changed_properties = true;
                Ok(())
            } else if meta.path.is_ident("handle") {
                config.handle = Some(meta.value()?.parse()?);
                Ok(())
            } else if meta.path.is_ident("object") {
                config.object = true;
                if meta.input.peek(Token![=]) {
                    config.object_name = Some(meta.value()?.parse()?);
                }
                Ok(())
            } else if meta.path.is_ident("name") {
                config.name = Some(meta.value()?.parse()?);
                Ok(())
            } else if meta.path.is_ident("property") {
                if meta.input.peek(syn::token::Paren) {
                    meta.parse_nested_meta(|inner| {
                        if inner.path.is_ident("skip") {
                            config.skip = true;
                            Ok(())
                        } else if inner.path.is_ident("readonly") {
                            config.readonly = true;
                            Ok(())
                        } else if inner.path.is_ident("name") {
                            config.name = Some(inner.value()?.parse()?);
                            Ok(())
                        } else {
                            Err(inner.error("unknown qobject property attribute"))
                        }
                    })
                } else {
                    Ok(())
                }
            } else {
                Err(meta.error("unknown qobject field attribute"))
            }
        })?;
    }
    Ok(config)
}
