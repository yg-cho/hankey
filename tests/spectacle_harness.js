// usage: jsc spectacle_harness.js -- <cases|shim> <input file> <calculations dir> <js file>...
//
// Spectacle evaluates its calculation files in JavaScriptCore with CoreGraphics rect
// functions bridged in from Objective-C. These shims stand in for that bridge.

function CGRectGetMaxX(r) { return r.x + r.width; }
function CGRectGetMaxY(r) { return r.y + r.height; }
function CGRectGetMidX(r) { return r.x + r.width / 2; }
function CGRectGetMidY(r) { return r.y + r.height / 2; }
function CGRectContainsRect(outer, inner) {
    return inner.x >= outer.x && inner.y >= outer.y
        && CGRectGetMaxX(inner) <= CGRectGetMaxX(outer)
        && CGRectGetMaxY(inner) <= CGRectGetMaxY(outer);
}

var calculations = {};
var windowPositionCalculationRegistry = {
    registerWindowPositionCalculationWithAction: function (calculation, action) {
        calculations[action] = calculation;
    },
};

var mode = arguments[0];
var lines = readFile(arguments[1]).split("\n").filter(function (l) { return l.length > 0; });
var dir = arguments[2];
for (var i = 3; i < arguments.length; i++) {
    load(dir + "/" + arguments[i]);
}

function rect(f, at) {
    return { x: f[at], y: f[at + 1], width: f[at + 2], height: f[at + 3] };
}
function show(r) {
    return [r.x, r.y, r.width, r.height].join(" ");
}

var out = [];
if (mode === "cases") {
    out.push("registered " + Object.keys(calculations).sort().join(" "));
    // id action source(4) dest(4) start(4) steps jitter(4 per step)
    lines.forEach(function (line) {
        var p = line.split(" ");
        var id = p[0];
        var calculation = calculations[p[1]];
        var f = p.map(Number);
        var source = rect(f, 2);
        var dest = rect(f, 6);
        var current = rect(f, 10);
        var steps = f[14];
        for (var s = 0; s < steps; s++) {
            var result = calculation(current, source, dest);
            out.push([id, s, show(current), show(result)].join(" "));
            var j = 15 + s * 4;
            current = {
                x: result.x + f[j],
                y: result.y + f[j + 1],
                width: result.width + f[j + 2],
                height: result.height + f[j + 3],
            };
        }
    });
} else if (mode === "shim") {
    lines.forEach(function (line) {
        var f = line.split(" ").map(Number);
        var a = rect(f, 0);
        var b = rect(f, 4);
        out.push([CGRectContainsRect(a, b) ? 1 : 0, CGRectGetMidX(a), CGRectGetMidY(a),
                  CGRectGetMaxX(a), CGRectGetMaxY(a)].join(" "));
    });
}
print(out.join("\n"));
