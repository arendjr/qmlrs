// Shared helpers imported by jsimport.qml.
// Top-level functions and variables are exposed through the import alias.

const palette = ["#79a8ff", "#3ddc97", "#ffcf70", "#d58cff"];
let visitCount = 0;

function accent(index) {
    return palette[Math.abs(index) % palette.length];
}

function describe(count) {
    if (count === 0) {
        return "No interactions yet";
    }
    if (count === 1) {
        return "1 interaction";
    }
    return count + " interactions";
}

function nextVisit() {
    visitCount += 1;
    return visitCount;
}

function visits() {
    return visitCount;
}

function phase(seed) {
    return 0.5 + 0.5 * Math.sin(seed * 0.7);
}
