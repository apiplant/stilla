// This script runs in mutool, with only server-generated paths and numbers.
var mupdfApi = typeof mupdf === "undefined" ? this : mupdf;
var document = mupdfApi.Document.openDocument
    ? mupdfApi.Document.openDocument(scriptArgs[0])
    : new mupdfApi.Document(scriptArgs[0]);
if (document.needsPassword()) throw new Error("This book requires a password");
var reflowable = document.isReflowable();
if (reflowable) document.layout(420, 600, Number(scriptArgs[3]));

var pages = document.countPages();
var pageNumber = Number(scriptArgs[1]);
if (pageNumber > pages) throw new Error("Page is outside the book");
if (pageNumber > 0) {
    var page = document.loadPage(pageNumber - 1);
    var bounds = page.getBounds();
    var scale = 2000 / Math.max(bounds[2] - bounds[0], bounds[3] - bounds[1]);
    if (!(scale > 0) || !isFinite(scale)) throw new Error("Invalid page size");
    var rgb = mupdfApi.ColorSpace ? mupdfApi.ColorSpace.DeviceRGB : mupdfApi.DeviceRGB;
    page.toPixmap([scale, 0, 0, scale, 0, 0], rgb, false)
        .saveAsPNG(scriptArgs[2]);
} else {
    var chapters = [];
    var addChapters = function (nodes, depth) {
        if (!nodes || depth > 12) return;
        for (var i = 0; i < nodes.length && chapters.length < 500; i++) {
            var node = nodes[i];
            var destination = typeof node.page === "number" ? node.page :
                node.uri ? document.resolveLink(node.uri) : -1;
            if (node.title && destination >= 0 && destination < pages)
                chapters.push({ title: node.title.slice(0, 300), page: destination + 1, depth: depth });
            addChapters(node.down, depth + 1);
        }
    };
    addChapters(document.loadOutline(), 0);
    print(JSON.stringify({ pages: pages, reflowable: reflowable, chapters: chapters }));
}
