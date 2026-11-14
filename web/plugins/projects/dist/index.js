import { For as e, Match as t, Show as n, Switch as r, createEffect as i, createMemo as a, createSignal as o, onCleanup as s } from "solid-js";
import { claimElement as c, className as l, createComponent as u, delegateEvents as d, effect as f, getOwner as p, insert as m, memo as h, ref as g, setAttribute as _, setProperty as v, setStyleProperty as y, template as b } from "@solidjs/web";
// ../../shell/src/markdown.ts
var x = (e) => e.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
function S(e) {
	let t = e.trim();
	return /^(https?:|mailto:|\/|#|\.)/i.test(t) || !/^[a-z][a-z0-9+.-]*:/i.test(t) ? t : "#";
}
var C = (e) => e;
function w(e) {
	let t = [], n = x(e).replace(/`([^`]+)`/g, (e, n) => `\u0000${t.push(n) - 1}\u0000`);
	return n = n.replace(/!\[([^\]]*)\]\(([^)\s]+)\)/g, (e, t, n) => `<img alt="${t}" src="${x(C(S(n)))}">`).replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (e, t, n) => `<a href="${S(n)}" target="_blank" rel="noopener">${t}</a>`).replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>").replace(/(^|[^*])\*([^*\s][^*]*)\*/g, "$1<em>$2</em>").replace(/~~([^~]+)~~/g, "<del>$1</del>"), n.replace(/\u0000(\d+)\u0000/g, (e, n) => `<code>${t[Number(n)]}</code>`);
}
var T = (e) => e.trim().replace(/^\||\|$/g, "").split("|").map((e) => e.trim());
function E(e, t) {
	t && (C = t);
	let n = e.replace(/\r\n?/g, "\n").split("\n"), r = [], i = 0;
	for (; i < n.length;) {
		let e = n[i];
		if (/^```(\w*)/.exec(e)) {
			let e = [];
			for (i++; i < n.length && !n[i].startsWith("```");) e.push(n[i++]);
			i++, r.push(`<pre><code>${x(e.join("\n"))}</code></pre>`);
			continue;
		}
		let t = /^(#{1,6})\s+(.*)$/.exec(e);
		if (t) {
			r.push(`<h${t[1].length}>${w(t[2])}</h${t[1].length}>`), i++;
			continue;
		}
		if (/^(-{3,}|\*{3,})\s*$/.test(e)) {
			r.push("<hr>"), i++;
			continue;
		}
		if (e.includes("|") && /^\s*\|?\s*:?-{3,}/.test(n[i + 1] ?? "")) {
			let t = T(e);
			i += 2;
			let a = [];
			for (; i < n.length && n[i].includes("|");) a.push(T(n[i++]));
			r.push(`<table><thead><tr>${t.map((e) => `<th>${w(e)}</th>`).join("")}</tr></thead><tbody>` + a.map((e) => `<tr>${e.map((e) => `<td>${w(e)}</td>`).join("")}</tr>`).join("") + "</tbody></table>");
			continue;
		}
		if (/^>\s?/.test(e)) {
			let e = [];
			for (; i < n.length && /^>\s?/.test(n[i]);) e.push(n[i++].replace(/^>\s?/, ""));
			r.push(`<blockquote>${E(e.join("\n"))}</blockquote>`);
			continue;
		}
		let a = /^(\s*)([-*+]|\d+\.)\s+(.*)$/;
		if (a.test(e)) {
			let t = /\d/.test(a.exec(e)[2]), o = [];
			for (; i < n.length && a.test(n[i]);) {
				let e = a.exec(n[i++])[3], t = /^\[( |x)\]\s+(.*)$/i.exec(e);
				e = t ? `<input type="checkbox" disabled${t[1] === " " ? "" : " checked"}> ${w(t[2])}` : w(e), o.push(`<li${t ? " class=\"task\"" : ""}>${e}</li>`);
			}
			r.push(t ? `<ol>${o.join("")}</ol>` : `<ul>${o.join("")}</ul>`);
			continue;
		}
		if (!e.trim()) {
			i++;
			continue;
		}
		let o = [];
		for (; i < n.length && n[i].trim() && !/^(#|```|>|\s*([-*+]|\d+\.)\s)/.test(n[i]);) o.push(n[i++]);
		r.push(`<p>${w(o.join(" "))}</p>`);
	}
	return r.join("\n");
}
// ../shared/live.ts
function D(e, t, n, r, i) {
	let [a, c] = o(), [l, u] = o(""), [d, f] = o(!1), p = "", m = 0, h = (e) => `/p/${t}/${e}?path=${encodeURIComponent(r())}`, g = (e) => {
		p = String(e.etag ?? ""), c(() => e[n]), i?.(e);
	}, _ = () => {
		let e = document.activeElement;
		return !!e && (e instanceof HTMLTextAreaElement || e instanceof HTMLInputElement && /^(text|search|)$/.test(e.type));
	}, v = !1, y = () => {
		v && !_() && (v = !1, x());
	}, b = () => setTimeout(y, 0);
	document.addEventListener("focusout", b);
	let x = async (t = !1) => {
		if (t && _()) v = !0;
		else try {
			let t = await e.fetch(h(n)), r = await t.json();
			if (!t.ok) throw Error(r?.error ?? t.statusText);
			m === 0 && (r.etag === p ? i?.(r) : g(r)), u("");
		} catch (e) {
			u(e instanceof Error ? e.message : String(e));
		}
	}, S = async (t) => {
		m++, f(!0);
		try {
			let n = await e.fetch(h("op"), {
				method: "POST",
				headers: { "content-type": "application/json" },
				body: JSON.stringify(Array.isArray(t) ? { ops: t } : t)
			}), r = await n.json();
			if (!n.ok) throw Error(r?.error ?? n.statusText);
			return g(r), r.outcomes ?? [];
		} catch (e) {
			throw x(), e;
		} finally {
			m--, f(m > 0);
		}
	}, C = (e) => {
		let t = a();
		if (t === void 0) return;
		let n = structuredClone(t);
		e(n), c(() => n);
	};
	x();
	let w, T = e.client.events(() => {
		clearTimeout(w), w = setTimeout(() => void x(!0), 60);
	}, {
		path: r(),
		onReset: () => void x(!0)
	});
	return s(() => {
		document.removeEventListener("focusout", b), T(), clearTimeout(w);
	}), {
		data: a,
		error: l,
		saving: d,
		op: S,
		guess: C,
		reload: x
	};
}
function O(e, t) {
	if (document.getElementById(e)) return;
	let n = document.createElement("style");
	n.id = e, n.textContent = t, document.head.append(n);
}
var k = (e) => "/f" + e.split("/").map(encodeURIComponent).join("/"), A = (e, t) => e.navigate(k(t));
async function j(e, t) {
	let n = /^stilla:\/\/f\/([0-9a-f-]{36})(.*)$/.exec(t);
	if (n) {
		let t = await e.fetch(`/api/fs/resolve?id=${n[1]}`);
		if (t.ok) {
			let n = await t.json();
			if (n.path) return A(e, n.path);
		}
	} else {
		if (t.startsWith("/")) return A(e, t.split("#")[0]);
		window.open(t, "_blank", "noopener");
	}
}
// ../docs/src/diagrams.ts
var M = "http://www.w3.org/2000/svg", N = [
	"#2f6fe4",
	"#e8590c",
	"#2b8a3e",
	"#ae3ec9",
	"#1098ad",
	"#c2255c",
	"#f59f00",
	"#5f3dc4"
];
function P(e, t = {}, n) {
	let r = document.createElementNS(M, e);
	for (let [e, n] of Object.entries(t)) r.setAttribute(e, String(n));
	return n?.append(r), r;
}
function F(e, t, n, r, i = {}) {
	let a = P("text", {
		x: t,
		y: n,
		...i
	}, e);
	return a.textContent = r, a;
}
function I(e, t) {
	let n = document.createElement("div");
	n.className = "diagram-error", n.textContent = t, e.append(n);
}
var L = {
	sin: Math.sin,
	cos: Math.cos,
	tan: Math.tan,
	asin: Math.asin,
	acos: Math.acos,
	atan: Math.atan,
	atan2: Math.atan2,
	sinh: Math.sinh,
	cosh: Math.cosh,
	tanh: Math.tanh,
	exp: Math.exp,
	ln: Math.log,
	log: (e, t) => t === void 0 ? Math.log10(e) : Math.log(t) / Math.log(e),
	log2: Math.log2,
	sqrt: Math.sqrt,
	cbrt: Math.cbrt,
	abs: Math.abs,
	floor: Math.floor,
	ceil: Math.ceil,
	round: Math.round,
	sign: Math.sign,
	min: Math.min,
	max: Math.max,
	pow: Math.pow,
	mod: (e, t) => (e % t + t) % t,
	sec: (e) => 1 / Math.cos(e),
	csc: (e) => 1 / Math.sin(e),
	cot: (e) => 1 / Math.tan(e)
}, R = {
	pi: Math.PI,
	π: Math.PI,
	e: Math.E,
	tau: 2 * Math.PI,
	inf: Infinity
};
function z(e) {
	let t = [], n = 0;
	for (; n < e.length;) {
		let r = e[n];
		if (/\s/.test(r)) {
			n++;
			continue;
		}
		let i = /^(\d+\.?\d*|\.\d+)(e[+-]?\d+)?/i.exec(e.slice(n));
		if (i) {
			t.push({
				k: "num",
				v: parseFloat(i[0])
			}), n += i[0].length;
			continue;
		}
		let a = /^[a-zA-Zπ_][a-zA-Z0-9_]*/.exec(e.slice(n));
		if (a) {
			let e = a[0];
			if (e in L || e in R || e.length === 1 || /\d|_/.test(e)) t.push({
				k: "id",
				v: e
			});
			else for (let n of e) t.push({
				k: "id",
				v: n
			});
			n += e.length;
		} else if ("+-*/^(),|·×÷−".includes(r)) t.push({
			k: "op",
			v: r === "·" || r === "×" ? "*" : r === "÷" ? "/" : r === "−" ? "-" : r
		}), n++;
		else throw Error(`Unexpected “${r}”`);
	}
	return t;
}
function B(e) {
	let t = z(e.replace(/\*\*/g, "^")), n = 0, r = () => t[n], i = (e) => r()?.k === "op" && r().v === e, a = (e) => {
		if (!i(e)) throw Error(`Expected “${e}”`);
		n++;
	}, o = 0, s = () => {
		let e = r();
		return e ? e.k !== "op" || e.v === "(" || e.v === "|" && o === 0 : !1;
	}, c = () => {
		let e = l();
		for (; i("+") || i("-");) {
			let r = t[n++].v, i = e, a = l();
			e = r === "+" ? (e) => i(e) + a(e) : (e) => i(e) - a(e);
		}
		return e;
	}, l = () => {
		let e = u();
		for (;;) if (i("*") || i("/")) {
			let r = t[n++].v, i = e, a = u();
			e = r === "*" ? (e) => i(e) * a(e) : (e) => i(e) / a(e);
		} else if (s()) {
			let t = e, n = d();
			e = (e) => t(e) * n(e);
		} else return e;
	}, u = () => {
		if (i("-")) {
			n++;
			let e = u();
			return (t) => -e(t);
		}
		return i("+") ? (n++, u()) : d();
	}, d = () => {
		let e = f();
		if (i("^")) {
			n++;
			let t = u();
			return (n) => e(n) ** +t(n);
		}
		return e;
	}, f = () => {
		let e = r();
		if (!e) throw Error("Unexpected end");
		if (n++, e.k === "num") {
			let t = e.v;
			return () => t;
		}
		if (e.k === "op" && e.v === "(") {
			let e = c();
			return a(")"), e;
		}
		if (e.k === "op" && e.v === "|") {
			o++;
			let e = c();
			return o--, a("|"), (t) => Math.abs(e(t));
		}
		if (e.k === "id") {
			let t = e.v, r = L[t];
			if (r) {
				if (i("(")) {
					n++;
					let e = [c()];
					for (; i(",");) n++, e.push(c());
					return a(")"), (t) => r(...e.map((e) => e(t)));
				}
				let e = d();
				return (t) => r(e(t));
			}
			if (t in R) {
				let e = R[t];
				return (n) => t in n ? n[t] : e;
			}
			return (e) => {
				let n = e[t];
				if (n === void 0) throw Error(`Unknown “${t}”`);
				return n;
			};
		}
		throw Error(`Unexpected “${e.v}”`);
	}, p = c();
	if (n < t.length) throw Error(`Unexpected “${t[n].v}”`);
	return p;
}
function V(e) {
	return B(e)({});
}
function H(e, t) {
	let n = e / Math.max(1, t), r = 10 ** Math.floor(Math.log10(n)), i = n / r;
	return (i < 1.5 ? 1 : i < 3 ? 2 : i < 7 ? 5 : 10) * r;
}
function U(e, t, n) {
	let r = H(t - e, n), i = [];
	for (let n = Math.ceil(e / r) * r; n <= t + r * 1e-9; n += r) i.push(Math.abs(n) < r * 1e-9 ? 0 : n);
	return i;
}
function W(e) {
	if (e === 0) return "0";
	let t = Math.abs(e);
	return t >= 1e5 || t < .001 ? e.toExponential(1).replace("e+", "e") : String(+e.toPrecision(4));
}
function G(e) {
	try {
		let t = V(e);
		return Number.isFinite(t) ? t : void 0;
	} catch {
		return;
	}
}
var K = /^(.+?)\.\.(.+)$/;
function q(e) {
	let t = {
		title: "",
		x: [-10, 10],
		params: [],
		fns: [],
		points: []
	};
	return e.split("\n").forEach((e, n) => {
		let r = e.replace(/#.*$/, "").trim();
		if (!r) return;
		let i;
		if (i = /^title\s*:\s*(.*)$/i.exec(r)) t.title = i[1];
		else if (i = /^([xy])\s*:\s*(.+)$/i.exec(r)) {
			let e = K.exec(i[2]);
			if (!e) throw Error(`Line ${n + 1}: write a range like ${i[1]}: -5..5`);
			let r = [V(e[1]), V(e[2])];
			if (!(r[1] > r[0])) throw Error(`Line ${n + 1}: the range must grow`);
			i[1].toLowerCase() === "x" ? t.x = r : t.y = r;
		} else if (i = /^points?\s*:\s*(.+)$/i.exec(r)) for (let e of i[1].matchAll(/\(\s*([^,()]+)\s*,\s*([^,()]+)\s*\)(?:\s*"([^"]*)")?/g)) t.points.push({
			x: V(e[1]),
			y: V(e[2]),
			label: e[3]
		});
		else if ((i = /^([a-zA-Z]\w*)\s*=\s*([^=]+?)(?:\s+in\s+(.+))?$/.exec(r)) && !/^y$/i.test(i[1]) && G(i[2]) !== void 0) {
			let e = G(i[2]), r = i[3] ? K.exec(i[3]) : null, a = Math.max(1, Math.abs(e) * 2);
			t.params.push({
				name: i[1],
				value: e,
				min: r ? V(r[1]) : Math.min(0, e - a),
				max: r ? V(r[2]) : Math.max(e + a, 1),
				line: n
			});
		} else {
			i = /^(?:([a-zA-Z]\w*)\s*(?:\(\s*x\s*\))?\s*=\s*)?(.+)$/.exec(r);
			let e = i[1] ? i[1] === "y" ? `y = ${i[2]}` : `${i[1]}(x) = ${i[2]}` : `y = ${i[2]}`;
			try {
				t.fns.push({
					label: e,
					fn: B(i[2]),
					color: N[t.fns.length % N.length]
				});
			} catch (e) {
				throw Error(`Line ${n + 1}: ${e instanceof Error ? e.message : e}`);
			}
		}
	}), t;
}
function ee(e, t, n) {
	e.replaceChildren();
	let r;
	try {
		r = q(t);
	} catch (t) {
		return I(e, `Plot: ${t instanceof Error ? t.message : t}`);
	}
	let i = r.title ? 34 : 14, a = Object.fromEntries(r.params.map((e) => [e.name, e.value])), [o, s] = r.x, c = 0, l = 0, u = () => {
		if (r.y) return [c, l] = r.y;
		let e = Infinity, t = -Infinity, n = [];
		for (let e of r.fns) for (let t = 0; t <= 200; t++) {
			let r;
			try {
				r = e.fn({
					...a,
					x: o + (s - o) * t / 200
				});
			} catch {
				continue;
			}
			Number.isFinite(r) && n.push(r);
		}
		for (let e of r.points) n.push(e.y);
		n.sort((e, t) => e - t), n.length && (e = n[Math.floor(n.length * .02)], t = n[Math.ceil(n.length * .98) - 1]), Number.isFinite(e) || ([e, t] = [-1, 1]), t - e < 1e-9 && ([e, t] = [e - 1, t + 1]);
		let i = (t - e) * .08;
		[c, l] = [e - i, t + i];
	};
	u();
	let d = {
		x0: o,
		x1: s,
		y0: c,
		y1: l
	}, f = P("svg", {
		viewBox: "0 0 640 380",
		class: "plot-svg",
		role: "img"
	}, e), p = (e) => 44 + (e - o) / (s - o) * 582, m = (e) => i + (l - e) / (l - c) * (380 - i - 30), h = (e) => o + (e - 44) / 582 * (s - o), g = P("g", {}, f), _ = P("g", { class: "plot-hover" }, f), v = () => {
		g.replaceChildren(), r.title && F(g, 320, 22, r.title, {
			class: "plot-title",
			"text-anchor": "middle"
		});
		let e = `clip-${Math.random().toString(36).slice(2)}`, t = P("defs", {}, g);
		P("rect", {
			x: 44,
			y: i,
			width: 582,
			height: 380 - i - 30
		}, P("clipPath", { id: e }, t));
		let n = P("g", { class: "plot-grid" }, g);
		for (let e of U(o, s, 10)) P("line", {
			x1: p(e),
			x2: p(e),
			y1: i,
			y2: 350
		}, n), F(g, p(e), 366, W(e), {
			class: "plot-tick",
			"text-anchor": "middle"
		});
		for (let e of U(c, l, 7)) P("line", {
			x1: 44,
			x2: 626,
			y1: m(e),
			y2: m(e)
		}, n), F(g, 38, m(e) + 4, W(e), {
			class: "plot-tick",
			"text-anchor": "end"
		});
		let u = P("g", { class: "plot-axis" }, g);
		o <= 0 && s >= 0 && P("line", {
			x1: p(0),
			x2: p(0),
			y1: i,
			y2: 350
		}, u), c <= 0 && l >= 0 && P("line", {
			x1: 44,
			x2: 626,
			y1: m(0),
			y2: m(0)
		}, u), P("rect", {
			x: 44,
			y: i,
			width: 582,
			height: 380 - i - 30,
			class: "plot-frame"
		}, g);
		let d = P("g", { "clip-path": `url(#${e})` }, g);
		for (let e of r.fns) {
			let t = "", n = !1, r;
			for (let i = 0; i <= 800; i++) {
				let u = o + (s - o) * i / 800, d;
				try {
					d = e.fn({
						...a,
						x: u
					});
				} catch {
					d = NaN;
				}
				let f = r !== void 0 && Math.abs(d - r) > (l - c) * 3;
				if ((!Number.isFinite(d) || f) && (n = !1), Number.isFinite(d)) {
					let e = Math.max(-1e4, Math.min(1e4, m(d)));
					t += `${n ? "L" : "M"}${p(u).toFixed(2)},${e.toFixed(2)}`, n = !0;
				}
				r = d;
			}
			P("path", {
				d: t,
				stroke: e.color,
				class: "plot-curve"
			}, d);
		}
		for (let e of r.points) P("circle", {
			cx: p(e.x),
			cy: m(e.y),
			r: 4,
			class: "plot-point"
		}, d), e.label && F(d, p(e.x) + 7, m(e.y) - 7, e.label, { class: "plot-tick" });
	};
	v();
	let y = document.createElement("div");
	y.className = "plot-foot", e.append(y);
	for (let e of r.fns) {
		let t = document.createElement("span");
		t.className = "plot-legend", t.style.setProperty("--c", e.color), t.textContent = e.label, y.append(t);
	}
	for (let e of r.params) {
		let i = document.createElement("label");
		i.className = "plot-param";
		let o = document.createElement("span"), s = document.createElement("input"), c = document.createElement("output");
		s.type = "range", s.min = String(e.min), s.max = String(e.max), s.step = String(H(e.max - e.min, 100)), s.value = String(e.value), o.textContent = e.name, c.textContent = W(e.value), s.addEventListener("input", () => {
			a[e.name] = Number(s.value), c.textContent = W(Number(s.value)), r.y || u(), v();
		}), s.addEventListener("change", () => {
			if (!n) return;
			let r = t.split("\n");
			r[e.line] = r[e.line].replace(/=\s*([^=]+?)(\s+in\s+.+)?$/, (e, t, n) => `= ${W(Number(s.value))}${n ?? ""}`), n(r.join("\n"));
		}), i.append(o, s, c), y.append(i);
	}
	let b = (e) => {
		let t = f.getBoundingClientRect();
		return {
			px: (e.clientX - t.left) / t.width * 640,
			py: (e.clientY - t.top) / t.height * 380
		};
	}, x;
	f.addEventListener("pointerdown", (e) => {
		let { px: t, py: n } = b(e);
		x = {
			px: t,
			py: n,
			x0: o,
			x1: s,
			y0: c,
			y1: l
		}, f.setPointerCapture(e.pointerId), e.preventDefault();
	}), f.addEventListener("pointerup", () => x = void 0), f.addEventListener("pointermove", (e) => {
		let { px: t, py: n } = b(e);
		if (x) {
			let e = (t - x.px) / 582 * (x.x1 - x.x0), r = (n - x.py) / (380 - i - 30) * (x.y1 - x.y0);
			[o, s, c, l] = [
				x.x0 - e,
				x.x1 - e,
				x.y0 + r,
				x.y1 + r
			], v();
		}
		if (_.replaceChildren(), t < 44 || t > 626 || n < i || n > 350) return;
		let u = h(t);
		P("line", {
			x1: t,
			x2: t,
			y1: i,
			y2: 350,
			class: "plot-cross"
		}, _);
		let d = 0;
		for (let e of r.fns) {
			let n;
			try {
				n = e.fn({
					...a,
					x: u
				});
			} catch {
				continue;
			}
			if (!Number.isFinite(n) || n < c || n > l) continue;
			P("circle", {
				cx: t,
				cy: m(n),
				r: 4,
				fill: e.color,
				class: "plot-dot"
			}, _);
			let r = F(_, t + 8, i + 16 + d++ * 16, `${W(n)}`, {
				class: "plot-readout",
				fill: e.color
			});
			t > 520 && (r.setAttribute("x", String(t - 8)), r.setAttribute("text-anchor", "end"));
		}
		F(_, t + (t > 520 ? -8 : 8), 344, `x = ${W(u)}`, {
			class: "plot-readout",
			"text-anchor": t > 520 ? "end" : "start"
		});
	}), f.addEventListener("pointerleave", () => _.replaceChildren()), f.addEventListener("wheel", (e) => {
		if (!e.ctrlKey && !e.metaKey) return;
		e.preventDefault();
		let { px: t, py: n } = b(e), r = Math.exp(e.deltaY * .002), a = h(t), u = l - (n - i) / (380 - i - 30) * (l - c);
		[o, s, c, l] = [
			a + (o - a) * r,
			a + (s - a) * r,
			u + (c - u) * r,
			u + (l - u) * r
		], v();
	}, { passive: !1 }), f.addEventListener("dblclick", (e) => {
		e.stopPropagation(), {x0: o, x1: s, y0: c, y1: l} = d, v();
	});
}
function te(e) {
	let t = {
		type: "bar",
		title: "",
		labels: [],
		series: [],
		stacked: !1,
		unit: ""
	}, n = (e) => e.split(",").map((e) => e.trim()).filter((e) => e !== "");
	if (e.split("\n").forEach((e, r) => {
		let i = e.replace(/(^|\s)#.*$/, "").trim();
		if (!i) return;
		let a = /^([^:]+):\s*(.*)$/.exec(i);
		if (!a) throw Error(`Line ${r + 1}: write “name: values”`);
		let o = a[1].trim(), s = a[2].trim();
		switch (o.toLowerCase()) {
			case "type": {
				let e = s.toLowerCase();
				if (![
					"bar",
					"hbar",
					"line",
					"area",
					"pie",
					"donut",
					"scatter"
				].includes(e)) throw Error(`Line ${r + 1}: type is bar, hbar, line, area, pie, donut or scatter`);
				t.type = e;
				return;
			}
			case "title":
				t.title = s;
				return;
			case "labels":
			case "x":
				t.labels = n(s);
				return;
			case "stacked":
				t.stacked = /^(true|yes|1)$/i.test(s);
				return;
			case "unit":
				t.unit = s;
				return;
		}
		let c = n(s).map((e) => {
			let t = Number(e.replace(/[_\s]/g, ""));
			if (!Number.isFinite(t)) throw Error(`Line ${r + 1}: “${e}” is not a number`);
			return t;
		});
		t.series.push({
			name: o,
			values: c,
			color: N[t.series.length % N.length]
		});
	}), !t.series.length) throw Error("add a series, like “Sales: 3, 5, 8”");
	let r = Math.max(...t.series.map((e) => e.values.length));
	for (; t.labels.length < r;) t.labels.push(String(t.labels.length + 1));
	return t;
}
function ne(e, t) {
	e.replaceChildren();
	let n;
	try {
		n = te(t);
	} catch (t) {
		return I(e, `Chart: ${t instanceof Error ? t.message : t}`);
	}
	let r = P("svg", {
		viewBox: "0 0 640 340",
		class: "plot-svg chart-svg",
		role: "img"
	}, e), i = document.createElement("div");
	i.className = "chart-tip", e.append(i);
	let a = (t, n) => {
		i.innerHTML = n;
		let r = e.getBoundingClientRect();
		i.style.left = `${t.clientX - r.left + 12}px`, i.style.top = `${t.clientY - r.top + 12}px`, i.style.display = "block";
	}, o = () => i.style.display = "none", s = (e) => e.replace(/[&<>"]/g, (e) => `&#${e.charCodeAt(0)};`), c = (e) => `${W(e)}${n.unit ? ` ${s(n.unit)}` : ""}`, l = (e, t) => {
		e.classList.add("chart-mark"), e.addEventListener("mousemove", (e) => a(e, t)), e.addEventListener("mouseleave", o);
	}, u = n.title ? 34 : 14;
	if (n.title && F(r, 320, 22, n.title, {
		class: "plot-title",
		"text-anchor": "middle"
	}), n.type === "pie" || n.type === "donut") {
		let e = n.series[0], t = e.values.reduce((e, t) => e + Math.max(0, t), 0) || 1, i = u + (340 - u) / 2, a = (340 - u) / 2 - 12, o = n.type === "donut" ? a * .58 : 0, d = -Math.PI / 2;
		e.values.forEach((e, u) => {
			let f = Math.max(0, e) / t * Math.PI * 2, p = +(f > Math.PI), m = (e, t) => `${230 + e * Math.cos(t)},${i + e * Math.sin(t)}`, h = f >= Math.PI * 2 - 1e-9 ? `M${m(a, 0)}A${a},${a} 0 1 1 ${m(a, Math.PI)}A${a},${a} 0 1 1 ${m(a, 0)}Z` : o ? `M${m(a, d)}A${a},${a} 0 ${p} 1 ${m(a, d + f)}L${m(o, d + f)}A${o},${o} 0 ${p} 0 ${m(o, d)}Z` : `M230,${i}L${m(a, d)}A${a},${a} 0 ${p} 1 ${m(a, d + f)}Z`, g = N[u % N.length];
			l(P("path", {
				d: h,
				fill: g,
				class: "chart-slice"
			}, r), `<b>${s(n.labels[u])}</b><br>${c(e)} · ${W(e / t * 100)}%`), d += f;
		}), n.labels.slice(0, e.values.length).forEach((n, i) => {
			let a = u + 20 + i * 22;
			P("rect", {
				x: 380,
				y: a - 10,
				width: 12,
				height: 12,
				rx: 3,
				fill: N[i % N.length]
			}, r), F(r, 400, a, `${n} — ${W((e.values[i] ?? 0) / t * 100)}%`, { class: "plot-tick chart-legend-text" });
		});
		return;
	}
	let d = n.type === "hbar", f = n.series.length > 1 || n.type === "scatter", p = d ? 90 : 50, m = f ? 50 : 30, h = n.labels.length, g = n.stacked && (n.type === "bar" || n.type === "hbar" || n.type === "area"), _ = 0, v = 0;
	n.type === "scatter" && (_ = Infinity, v = -Infinity);
	for (let e = 0; e < h; e++) {
		let t = 0, r = 0;
		for (let i of n.series) {
			let a = i.values[e] ?? 0;
			g ? a >= 0 ? t += a : r += a : (t = Math.max(t, a), r = Math.min(r, a)), n.type === "scatter" && (_ = Math.min(_, a), v = Math.max(v, a));
		}
		n.type !== "scatter" && (v = Math.max(v, t), _ = Math.min(_, r));
	}
	if (n.type === "scatter") {
		let e = (v - _) * .1 || 1;
		_ -= e, v += e;
	} else v === _ && (v = _ + 1);
	let y = U(_, v, 6);
	n.type !== "scatter" && (_ = Math.min(_, y[0]), v = Math.max(v, y[y.length - 1]));
	let b = 640 - p - 14, x = 340 - u - m, S = (e) => d ? p + (e - _) / (v - _) * b : u + (v - e) / (v - _) * x, C = P("g", { class: "plot-grid" }, r);
	for (let e of U(_, v, 6)) d ? (P("line", {
		x1: S(e),
		x2: S(e),
		y1: u,
		y2: 340 - m
	}, C), F(r, S(e), 340 - m + 16, W(e), {
		class: "plot-tick",
		"text-anchor": "middle"
	})) : (P("line", {
		x1: p,
		x2: 626,
		y1: S(e),
		y2: S(e)
	}, C), F(r, p - 6, S(e) + 4, W(e), {
		class: "plot-tick",
		"text-anchor": "end"
	}));
	let w = P("g", { class: "plot-axis" }, r);
	d ? P("line", {
		x1: S(0),
		x2: S(0),
		y1: u,
		y2: 340 - m
	}, w) : P("line", {
		x1: p,
		x2: 626,
		y1: S(Math.max(_, 0)),
		y2: S(Math.max(_, 0))
	}, w);
	let T = n.type === "scatter" ? n.labels.map(Number) : [], E = T.every(Number.isFinite) && T.length ? T : n.labels.map((e, t) => t), D = Math.min(...E), O = Math.max(...E), k = (d ? x : b) / Math.max(1, h), A = (e) => n.type === "scatter" ? p + (E[e] - D) / (O - D || 1) * b : (d ? u : p) + k * (e + .5);
	if (n.labels.forEach((e, t) => {
		n.type !== "scatter" && (d ? F(r, p - 8, A(t) + 4, e, {
			class: "plot-tick",
			"text-anchor": "end"
		}) : F(r, A(t), 340 - m + 16, e, {
			class: "plot-tick",
			"text-anchor": "middle"
		}));
	}), n.type === "scatter") for (let e of U(D, O, 8)) F(r, p + (e - D) / (O - D || 1) * b, 340 - m + 16, W(e), {
		class: "plot-tick",
		"text-anchor": "middle"
	});
	let j = n.series.length;
	if (n.type === "bar" || n.type === "hbar") {
		let e = Array(h).fill(0), t = Array(h).fill(0);
		n.series.forEach((i, a) => {
			i.values.forEach((o, u) => {
				let f, p, m, h;
				if (g) {
					let n = o >= 0 ? e[u] : t[u];
					f = S(n), p = S(n + o), o >= 0 ? e[u] += o : t[u] += o, h = k * .62, m = A(u) - h / 2;
				} else f = S(0), p = S(o), h = k * .72 / j, m = A(u) - k * .72 / 2 + a * h;
				let _ = d ? {
					x: Math.min(f, p),
					y: m,
					width: Math.abs(p - f),
					height: Math.max(1, h - 2)
				} : {
					x: m,
					y: Math.min(f, p),
					width: Math.max(1, h - 2),
					height: Math.abs(p - f)
				};
				l(P("rect", {
					..._,
					rx: 3,
					fill: i.color
				}, r), `<b>${s(n.labels[u])}</b><br>${s(i.name)}: ${c(o)}`);
			});
		});
	} else {
		let e = Array(h).fill(0);
		n.series.forEach((t) => {
			let i = t.values.map((t, n) => {
				let r = g ? e[n] : 0;
				return g && (e[n] += t), {
					x: A(n),
					y: S(r + t),
					y0: S(r),
					v: t,
					i: n
				};
			});
			if (n.type !== "scatter") {
				let e = i.map((e, t) => `${t ? "L" : "M"}${e.x},${e.y}`).join("");
				n.type === "area" && P("path", {
					d: `${e}${[...i].reverse().map((e) => `L${e.x},${e.y0}`).join("")}Z`,
					fill: t.color,
					class: "chart-area"
				}, r), P("path", {
					d: e,
					stroke: t.color,
					class: "plot-curve"
				}, r);
			}
			for (let e of i) l(P("circle", {
				cx: e.x,
				cy: e.y,
				r: n.type === "scatter" ? 5 : 4,
				fill: t.color,
				class: "chart-point"
			}, r), `<b>${s(n.labels[e.i])}</b><br>${s(t.name)}: ${c(e.v)}`);
		});
	}
	if (f) {
		let e = p;
		for (let t of n.series) P("rect", {
			x: e,
			y: 322,
			width: 12,
			height: 12,
			rx: 3,
			fill: t.color
		}, r), F(r, e + 17, 332, t.name, { class: "plot-tick chart-legend-text" }), e += 30 + t.name.length * 7;
	}
}
function re(e) {
	let t = {
		system: "",
		actors: [],
		cases: [],
		links: [],
		deps: [],
		generalizes: []
	}, n = (e) => e.trim().replace(/^\((.*)\)$/, "$1").replace(/^"(.*)"$/, "$1").trim(), r = (e) => {
		t.actors.includes(e) || t.actors.push(e);
	}, i = (e) => {
		t.cases.includes(e) || t.cases.push(e);
	};
	if (e.split("\n").forEach((e, a) => {
		let o = e.replace(/(^|\s)#.*$/, "").trim();
		if (!o) return;
		let s;
		if (s = /^system\s*:\s*(.*)$/i.exec(o)) t.system = s[1].trim();
		else if (s = /^actor\s+(.+)$/i.exec(o)) r(n(s[1]));
		else if (s = /^(?:usecase|case)\s+(.+)$/i.exec(o)) i(n(s[1]));
		else if (s = /^(.+?)\s*--\|>\s*(.+)$/.exec(o)) r(n(s[1])), r(n(s[2])), t.generalizes.push({
			from: n(s[1]),
			to: n(s[2])
		});
		else if (s = /^(.+?)\s*\.\.?>\s*(.+?)(?:\s*:\s*(\w+))?$/.exec(o)) {
			let e = n(s[1]), r = n(s[2]);
			i(e), i(r), t.deps.push({
				from: e,
				to: r,
				kind: (s[3] ?? "include").toLowerCase()
			});
		} else if (s = /^(.+?)\s*(?:->|--)\s*(.+)$/.exec(o)) {
			let e = n(s[1]), o = n(s[2]);
			if (t.cases.includes(e) && !t.actors.includes(e)) throw Error(`Line ${a + 1}: “${e}” is a use case; put the actor first`);
			r(e), i(o), t.links.push({
				actor: e,
				uc: o
			});
		} else throw Error(`Line ${a + 1}: write “Actor -> Use case”, “A ..> B : include” or “actor Name”`);
	}), !t.actors.length && !t.cases.length) throw Error("add an actor and a use case, like “User -> Sign in”");
	return t;
}
function ie(e, t) {
	let n = [], r = "";
	for (let i of e.split(/\s+/)) r && (r + " " + i).length > t ? (n.push(r), r = i) : r = r ? `${r} ${i}` : i;
	return r && n.push(r), n;
}
function ae(e, t) {
	e.replaceChildren();
	let n;
	try {
		n = re(t);
	} catch (t) {
		return I(e, `Use case: ${t instanceof Error ? t.message : t}`);
	}
	let r = /* @__PURE__ */ new Map();
	n.actors.forEach((e, t) => r.set(e, t % 2 == 0 ? "l" : "r"));
	let i = /* @__PURE__ */ new Map();
	for (let e of n.cases) {
		let t = n.links.filter((t) => t.uc === e).map((e) => r.get(e.actor));
		i.set(e, t.length ? t.every((e) => e === "r") ? 2 : 0 : 1);
	}
	let a = [
		0,
		1,
		2
	].filter((e) => n.cases.some((t) => i.get(t) === e)), o = new Map(a.map((e, t) => [e, t])), s = Math.max(1, a.length), c = n.system ? 34 : 14, l = /* @__PURE__ */ new Map();
	for (let e of [0, 2]) n.cases.filter((t) => i.get(t) === e).forEach((e, t) => l.set(e, t));
	let u = n.cases.filter((e) => i.get(e) === 1);
	for (let e = 0; e < 2; e++) {
		let e = u.map((e, t) => {
			let r = n.deps.flatMap((t) => t.from === e ? [t.to] : t.to === e ? [t.from] : []).filter((t) => l.has(t) && t !== e);
			return {
				u: e,
				r: r.length ? r.reduce((e, t) => e + l.get(t), 0) / r.length : t
			};
		}).sort((e, t) => e.r - t.r), t = -Infinity;
		for (let n of e) {
			let e = Math.max(n.r, t + 1);
			l.set(n.u, e), t = e;
		}
	}
	let d = Math.max(1, ...[...l.values()].map((e) => e + 1)), f = 52 + s * 150 + (s - 1) * 56, p = c + 26 + (d - 1) * 76 + 54 + 26, m = n.actors.some((e) => r.get(e) === "r"), h = 140 + f + (m ? 140 : 20), g = 10 + p + 10, _ = P("svg", {
		viewBox: `0 0 ${h} ${g}`,
		class: "uml-svg",
		role: "img",
		style: `max-width:${h}px`
	}, e), v = P("defs", {}, _), y = (e, t, n) => {
		let r = P("marker", {
			id: e,
			viewBox: "0 0 12 12",
			refX: 11,
			refY: 6,
			markerWidth: 12,
			markerHeight: 12,
			orient: "auto-start-reverse",
			markerUnits: "userSpaceOnUse"
		}, v);
		P("path", {
			d: t,
			class: n
		}, r);
	}, b = Math.random().toString(36).slice(2);
	y(`open-${b}`, "M1,1 L11,6 L1,11", "uml-arrow-open"), y(`tri-${b}`, "M1,1 L11,6 L1,11 Z", "uml-arrow-tri"), P("rect", {
		x: 140,
		y: 10,
		width: f,
		height: p,
		rx: 10,
		class: "uml-system"
	}, _), n.system && F(_, 140 + f / 2, 32, n.system, {
		class: "uml-system-title",
		"text-anchor": "middle"
	});
	let x = /* @__PURE__ */ new Map();
	for (let e of n.cases) {
		let t = o.get(i.get(e)), r = n.cases.filter((t) => i.get(t) === i.get(e)), a = i.get(e) === 1 ? 0 : (d - r.length) * 76 / 2;
		x.set(e, {
			x: 166 + t * 206 + 75,
			y: 10 + c + 26 + a + l.get(e) * 76 + 27
		});
	}
	let S = /* @__PURE__ */ new Map();
	for (let e of ["l", "r"]) {
		let t = n.actors.filter((t) => r.get(t) === e).map((e) => {
			let t = n.links.filter((t) => t.actor === e).map((e) => x.get(e.uc).y);
			return {
				a: e,
				y: t.length ? t.reduce((e, t) => e + t, 0) / t.length : 10 + p / 2
			};
		}).sort((e, t) => e.y - t.y);
		for (let e = 1; e < t.length; e++) t[e].y = Math.max(t[e].y, t[e - 1].y + 96);
		let i = t.length ? t[t.length - 1].y - (g - 56) : 0;
		for (let n of t) n.y = Math.max(46, n.y - Math.max(0, i)), S.set(n.a, {
			x: e === "l" ? 65 : 140 + f + 30 + 55,
			y: n.y
		});
	}
	let C = (e, t) => {
		let n = t.x - e.x, r = t.y - e.y, i = 1 / Math.sqrt(n * n / 5625 + r * r / 729 || 1);
		return {
			x: e.x + n * i,
			y: e.y + r * i
		};
	}, w = P("g", {}, _);
	for (let e of n.links) {
		let t = S.get(e.actor), n = x.get(e.uc), r = {
			x: t.x + (n.x > t.x ? 22 : -22),
			y: t.y - 6
		}, i = C(n, r);
		P("line", {
			x1: r.x,
			y1: r.y,
			x2: i.x,
			y2: i.y,
			class: "uml-assoc"
		}, w);
	}
	for (let e of n.generalizes) {
		let t = S.get(e.from), n = S.get(e.to);
		if (!t || !n) continue;
		let r = Math.sign(n.y - t.y) || 1;
		P("line", {
			x1: t.x,
			y1: t.y + r * 46,
			x2: n.x,
			y2: n.y - r * 40,
			class: "uml-assoc",
			"marker-end": `url(#tri-${b})`
		}, w);
	}
	for (let e of n.deps) {
		let t = x.get(e.from), n = x.get(e.to), r = C(t, n), i = C(n, t);
		P("line", {
			x1: r.x,
			y1: r.y,
			x2: i.x,
			y2: i.y,
			class: "uml-dep",
			"marker-end": `url(#open-${b})`
		}, w);
		let a = (r.x + i.x) / 2, o = (r.y + i.y) / 2;
		Math.abs(i.x - r.x) < Math.abs(i.y - r.y) ? F(w, a + 8, o + 4, `«${e.kind}»`, { class: "uml-stereo" }) : F(w, a, o - 6, `«${e.kind}»`, {
			class: "uml-stereo",
			"text-anchor": "middle"
		});
	}
	for (let [e, t] of x) {
		P("ellipse", {
			cx: t.x,
			cy: t.y,
			rx: 75,
			ry: 27,
			class: "uml-case"
		}, _);
		let n = ie(e, 20).slice(0, 3);
		n.forEach((e, r) => F(_, t.x, t.y + 4 + (r - (n.length - 1) / 2) * 14, e, {
			class: "uml-label",
			"text-anchor": "middle"
		}));
	}
	for (let [e, t] of S) {
		let n = P("g", { class: "uml-actor" }, _), { x: r, y: i } = t;
		P("circle", {
			cx: r,
			cy: i - 30,
			r: 9
		}, n), P("line", {
			x1: r,
			y1: i - 21,
			x2: r,
			y2: i + 4
		}, n), P("line", {
			x1: r - 16,
			y1: i - 12,
			x2: r + 16,
			y2: i - 12
		}, n), P("line", {
			x1: r,
			y1: i + 4,
			x2: r - 13,
			y2: i + 24
		}, n), P("line", {
			x1: r,
			y1: i + 4,
			x2: r + 13,
			y2: i + 24
		}, n), ie(e, 16).slice(0, 2).forEach((e, t) => F(_, r, i + 40 + t * 14, e, {
			class: "uml-label",
			"text-anchor": "middle"
		}));
	}
}
// src/types.ts
var oe = {
	enabled: !0,
	done: "implemented",
	reopened: "approved",
	from: [
		"draft",
		"review",
		"approved"
	]
}, se = [
	"functional",
	"quality",
	"performance",
	"constraint"
], ce = [
	"mandatory",
	"desirable",
	"optional"
], J = [
	"draft",
	"review",
	"approved",
	"implemented",
	"verified",
	"rejected"
];
function Y(e, t = "") {
	let n = t ? `${t}.${e.key}` : e.key;
	return [{
		path: n,
		product: e,
		depth: t ? t.split(".").length : 0
	}, ...(e.products ?? []).flatMap((e) => Y(e, n))];
}
function X(e, t) {
	return Y(e).find((e) => e.path === t)?.product;
}
function Z(e, t = 0, n) {
	return e.flatMap((e) => [{
		r: e,
		depth: t,
		parent: n
	}, ...Z(e.children ?? [], t + 1, e.code)]);
}
function le(e, t) {
	let n = t.split("."), r = /* @__PURE__ */ new Map(), i = e;
	for (let t of e.actors ?? []) r.set(t.id, t);
	for (let e of n.slice(1)) {
		i = i?.products?.find((t) => t.key === e);
		for (let e of i?.actors ?? []) r.set(e.id, e);
	}
	return [...r.values()];
}
function ue(e, t) {
	let n = e.board ?? void 0, r = e;
	for (let e of t.split(".").slice(1)) r = r?.products?.find((t) => t.key === e), r?.board && (n = r.board);
	return n;
}
// src/Requirements.tsx
var de = /* @__PURE__ */ b("<span class=pj-issue-col>"), fe = /* @__PURE__ */ b("<button type=button class=pj-issue><!><!>"), pe = /* @__PURE__ */ b("<div class=pj-drop-top>Drop here to put it last at the top level"), me = /* @__PURE__ */ b("<p class=pj-muted>No requirements<!>."), he = /* @__PURE__ */ b("<div class=pj-split><div class=pj-list><div class=pj-filters><input type=search placeholder=Filter…><select aria-label=Type><option value>All types</option></select><select aria-label=Priority><option value>All priorities</option></select><select aria-label=Status><option value>All statuses</option></select><button type=button class=pj-primary>+ Requirement</button></div><table class=\"pj-table pj-reqs\"><thead><tr><th>Code</th><th>Title</th><th>Type</th><th>Priority</th><th>Status</th><th>Use cases</th><th>Issues</th></tr></thead><tbody></tbody></table><!><!>"), Q = /* @__PURE__ */ b("<option>"), ge = /* @__PURE__ */ b("<div class=pj-confirm>Move <b></b> <!>:<button type=button>Keep code</button><button type=button>Renumber</button><button type=button class=pj-link>Cancel"), _e = /* @__PURE__ */ b("<b>"), ve = /* @__PURE__ */ b("<button type=button class=pj-twisty>"), ye = /* @__PURE__ */ b("<button type=button class=pj-suggest title=\"Suggested by its issues\">→ "), be = /* @__PURE__ */ b("<tr class=pj-req-row draggable=true><td class=pj-code><!><!></td><td><input class=\"pj-req-title pj-inline\"></td><td><select></select></td><td><select></select></td><td><select></select></td><td class=pj-ucs></td><td><button type=button class=pj-icon title=\"Add a sub-requirement\">+"), xe = /* @__PURE__ */ b("<span class=pj-twisty>"), Se = /* @__PURE__ */ b("<button type=button class=pj-uc-chip>"), Ce = /* @__PURE__ */ b("<textarea class=pj-area rows=5 placeholder=\"What and why (Markdown)…\">"), we = /* @__PURE__ */ b("<button type=button class=pj-primary>"), Te = /* @__PURE__ */ b("<aside class=pj-detail><header class=pj-detail-head><span class=pj-code></span><span class=pj-grow></span><button type=button class=pj-danger>Delete</button><button type=button class=pj-icon title=Close>✕</button></header><textarea class=pj-detail-title rows=1></textarea><div class=pj-props><label>Type</label><select></select><label>Priority</label><select></select><label>Status</label><select></select><label>Source</label><input placeholder=\"Interview, regulation…\"><label>Tags</label><input placeholder=\"auth, billing\"></div><section class=pj-section><h4>Description<button type=button class=pj-link></button></h4></section><section class=pj-section><h4>Acceptance criteria</h4></section><section class=pj-section><h4>Rationale</h4><textarea class=pj-area rows=2></textarea></section><section class=pj-section><h4>Use cases</h4></section><section class=pj-section><h4>Issues</h4><!><!>"), Ee = /* @__PURE__ */ b("<div class=pj-md>"), De = /* @__PURE__ */ b("<p class=pj-muted>Not covered by a use case yet."), Oe = /* @__PURE__ */ b("<button type=button class=pj-uc-chip> <!>"), ke = /* @__PURE__ */ b("<div class=pj-issue-row><span>"), Ae = /* @__PURE__ */ b("<p class=pj-muted>Set a board in Overview to create issues."), je = /* @__PURE__ */ b("<div class=pj-list-editor><input class=pj-list-add>"), Me = /* @__PURE__ */ b("<div class=pj-list-item><span class=pj-bullet>•</span><input><button type=button class=pj-icon title=Remove>✕"), Ne = /* @__PURE__ */ b("<section class=pj-section><h4>History<button type=button class=pj-link>"), Pe = /* @__PURE__ */ b("<p class=pj-muted>Loading…"), Fe = /* @__PURE__ */ b("<ul class=pj-history>"), Ie = /* @__PURE__ */ b("<p class=pj-muted>No recorded changes yet."), Le = /* @__PURE__ */ b("<li><span></span><span class=pj-muted>v<!> · <!><!>"), Re = /* @__PURE__ */ b("<div class=pj-hist-detail>");
function ze(e, t, n) {
	let r = ue(e.project().product, t);
	return r ? e.issues()[r]?.[n] : void 0;
}
function Be(e) {
	let t = () => ze(e.ctx, e.path, e.id);
	var r = fe(), i = r.firstChild, a = i.nextSibling;
	return r._$$click = () => {
		let t = ue(e.ctx.project().product, e.path);
		t && j(e.ctx.sdk, t);
	}, m(r, () => e.id, i), m(r, u(n, {
		get when() {
			return t();
		},
		get children() {
			var e = de();
			return m(e, () => t().column_name), e;
		}
	}), a), f(() => ({
		e: !!t()?.done,
		t: !!t()?.archived,
		a: t() ? `${t().title} — ${t().column_name}` : "Not found on the board"
	}), ({ e, t, a: n }, i) => {
		e !== i?.e && r.classList.toggle("done", e), t !== i?.t && r.classList.toggle("archived", t), n !== i?.a && _(r, "title", n);
	}), r;
}
function Ve(e, t, n) {
	let r = n.issues ?? [];
	if (!r.length) return;
	let i = r.map((n) => ze(e, t, n)).every((e) => e && (e.done || e.archived)), a = e.project().sync ?? oe;
	if (i && a.from.includes(n.status) && n.status !== a.done) return a.done;
	if (!i && n.status === a.done && a.reopened !== a.done) return a.reopened;
}
function He(t) {
	let r = () => X(t.ctx.project().product, t.path), [i, s] = o(""), [c, d] = o(""), [p, g] = o(""), [b, x] = o(""), [S, C] = o(), [w, T] = o(), [E, D] = o("in"), [O, k] = o(), A = (e) => Z(r()?.requirements ?? []).find((t) => t.r.code === e)?.parent ?? null, j = (e) => e ? Z(r()?.requirements ?? []).find((t) => t.r.code === e)?.r.children ?? [] : r()?.requirements ?? [], M = (e, n, r) => {
		let i, a;
		if (r === "in") i = n, a = null;
		else {
			i = A(n);
			let t = j(i).filter((t) => t.code !== e), o = t.findIndex((e) => e.code === n);
			a = r === "before" ? n : t[o + 1]?.code ?? null;
		}
		i === A(e) ? t.ctx.run({
			op: "move_requirement",
			product: t.path,
			code: e,
			parent: i,
			before: a,
			renumber: !1
		}) : k({
			code: e,
			parent: i,
			before: a
		});
	}, [N, P] = o(/* @__PURE__ */ new Set()), F = a(() => {
		let e = r();
		if (!e) return [];
		let t = !!(i() || c() || p() || b()), n = N(), a = Z(e.requirements);
		return a.filter(({ r: e, parent: r }) => {
			if (t) {
				let t = b().toLowerCase();
				return (!i() || e.type === i()) && (!c() || e.priority === c()) && (!p() || e.status === p()) && (!t || e.code.toLowerCase().includes(t) || e.title.toLowerCase().includes(t));
			}
			let o = r;
			for (; o;) {
				if (n.has(o)) return !1;
				o = a.find((e) => e.r.code === o)?.parent;
			}
			return !0;
		});
	}), I = (e) => (r()?.use_cases ?? []).filter((t) => (t.requirements ?? []).includes(e)), L = (e, n) => t.ctx.run({
		op: "update_requirement",
		product: t.path,
		code: e,
		...n
	}), R = (e) => `${t.path}.${e}`, z = async (e) => {
		let n = (await t.ctx.run({
			op: "add_requirement",
			product: t.path,
			parent: e ?? null,
			title: "New requirement"
		}))[0]?.code;
		n && (t.select(n), requestAnimationFrame(() => {
			let e = document.querySelector(`.pj-req-title[data-code="${n}"]`);
			e?.focus(), e?.select();
		}));
	}, B = () => {
		let e = t.selected;
		return e ? Z(r()?.requirements ?? []).find((t) => t.r.code === e)?.r : void 0;
	};
	var V = he(), H = V.firstChild, U = H.firstChild, W = U.firstChild, G = W.nextSibling;
	G.firstChild;
	var K = G.nextSibling;
	K.firstChild;
	var q = K.nextSibling;
	q.firstChild;
	var ee = q.nextSibling, te = U.nextSibling, ne = te.firstChild.nextSibling, re = te.nextSibling, ie = re.nextSibling;
	return W._$$input = (e) => x(e.currentTarget.value), G.addEventListener("change", (e) => s(e.currentTarget.value)), m(G, u(e, {
		each: se,
		children: (e) => (() => {
			var t = Q();
			return t.value = e, m(t, e), t;
		})()
	}), null), K.addEventListener("change", (e) => d(e.currentTarget.value)), m(K, u(e, {
		each: ce,
		children: (e) => (() => {
			var t = Q();
			return t.value = e, m(t, e), t;
		})()
	}), null), q.addEventListener("change", (e) => g(e.currentTarget.value)), m(q, u(e, {
		each: J,
		children: (e) => (() => {
			var t = Q();
			return t.value = e, m(t, e), t;
		})()
	}), null), ee._$$click = () => void z(), m(H, u(n, {
		get when() {
			return O();
		},
		children: (e) => (() => {
			var n = ge(), r = n.firstChild.nextSibling, i = r.nextSibling.nextSibling, a = i.nextSibling.nextSibling, o = a.nextSibling, s = o.nextSibling;
			return m(r, () => e().code), m(n, (() => {
				var t = h(() => !!e().parent);
				return () => t() ? ["under ", (() => {
					var t = _e();
					return m(t, () => e().parent), t;
				})()] : "to the top";
			})(), i), a._$$click = () => (t.ctx.run({
				op: "move_requirement",
				product: t.path,
				...e(),
				renumber: !1
			}), k(void 0)), o._$$click = () => (t.ctx.run({
				op: "move_requirement",
				product: t.path,
				...e(),
				renumber: !0
			}), k(void 0)), s._$$click = () => k(void 0), n;
		})()
	}), te), ne.addEventListener("dragover", (e) => {
		S() && e.target === e.currentTarget && e.preventDefault();
	}), m(ne, u(e, {
		get each() {
			return F();
		},
		children: ({ r, depth: i }) => {
			let a = () => (r.children ?? []).length > 0, o = () => Ve(t.ctx, t.path, r);
			var s = be(), c = s.firstChild, d = c.firstChild, p = d.nextSibling, h = c.nextSibling, g = h.firstChild, b = h.nextSibling, x = b.firstChild, O = b.nextSibling, k = O.firstChild, A = O.nextSibling, j = A.firstChild, F = A.nextSibling, R = F.nextSibling, B = R.firstChild;
			return s._$$click = (e) => {
				e.target.closest("input,select,button") || t.select(r.code);
			}, s.addEventListener("drop", (e) => {
				e.preventDefault();
				let t = S();
				C(void 0), T(void 0), t && t !== r.code && M(t, r.code, E());
			}), s.addEventListener("dragover", (e) => {
				let t = S();
				if (!t || t === r.code) return;
				e.preventDefault();
				let n = e.currentTarget.getBoundingClientRect(), i = (e.clientY - n.top) / n.height;
				D(i < .28 ? "before" : i > .72 ? "after" : "in"), T(r.code);
			}), s.addEventListener("dragend", () => (C(void 0), T(void 0))), s.addEventListener("dragstart", (e) => {
				e.dataTransfer.setData("text/plain", r.code), C(r.code);
			}), y(c, "padding-left", `${i * 18 + 6}px`), m(c, u(n, {
				get when() {
					return a();
				},
				get fallback() {
					return xe();
				},
				get children() {
					var e = ve();
					return e._$$click = () => {
						let e = new Set(N());
						e.has(r.code) ? e.delete(r.code) : e.add(r.code), P(e);
					}, m(e, () => N().has(r.code) ? "▸" : "▾"), e;
				}
			}), d), m(c, () => r.code, p), g._$$keydown = (e) => e.key === "Enter" && e.currentTarget.blur(), g.addEventListener("change", (e) => e.currentTarget.value.trim() && void L(r.code, { title: e.currentTarget.value })), x.addEventListener("change", (e) => void L(r.code, { type: e.currentTarget.value })), m(x, u(e, {
				each: se,
				children: (e) => (() => {
					var t = Q();
					return t.value = e, m(t, e), t;
				})()
			})), k.addEventListener("change", (e) => void L(r.code, { priority: e.currentTarget.value })), m(k, u(e, {
				each: ce,
				children: (e) => (() => {
					var t = Q();
					return t.value = e, m(t, e), t;
				})()
			})), j.addEventListener("change", (e) => void L(r.code, { status: e.currentTarget.value })), m(j, u(e, {
				each: J,
				children: (e) => (() => {
					var t = Q();
					return t.value = e, m(t, e), t;
				})()
			})), m(A, u(n, {
				get when() {
					return o();
				},
				get children() {
					var e = ye();
					return e.firstChild, e._$$click = () => void L(r.code, { status: o() }), m(e, o, null), e;
				}
			}), null), m(F, u(e, {
				get each() {
					return I(r.code);
				},
				children: (e) => (() => {
					var n = Se();
					return n._$$click = () => t.ctx.open(t.path, "use-cases", e.code), m(n, () => e.code), f(() => e.title, (e) => {
						_(n, "title", e);
					}), n;
				})()
			})), m(R, u(e, {
				get each() {
					return r.issues ?? [];
				},
				children: (e) => u(Be, {
					get ctx() {
						return t.ctx;
					},
					get path() {
						return t.path;
					},
					id: e
				})
			}), B), B._$$click = () => void z(r.code), f(() => ({
				e: t.selected === r.code,
				t: w() === r.code && E() === "in",
				a: w() === r.code && E() === "before",
				o: w() === r.code && E() === "after",
				i: !(r.priority !== "mandatory" || I(r.code).length),
				n: r.code,
				s: r.code,
				h: r.title,
				r: `pj-type t-${r.type}`,
				d: r.type,
				l: `pj-badge pr-${r.priority}`,
				u: r.priority,
				c: `pj-badge st-${r.status}`,
				w: r.status
			}), ({ e, t, a: n, o: r, i, n: a, s: o, h: c, r: u, d, l: f, u: p, c: m, w: h }, y) => {
				e !== y?.e && s.classList.toggle("on", e), t !== y?.t && s.classList.toggle("over", t), n !== y?.a && s.classList.toggle("over-before", n), r !== y?.o && s.classList.toggle("over-after", r), i !== y?.i && s.classList.toggle("uncovered", i), a !== y?.n && _(s, "data-code", a), o !== y?.s && _(g, "data-code", o), g.value = c ?? "", l(x, u, y?.r), v(x, "value", d), l(k, f, y?.l), v(k, "value", p), l(j, m, y?.c), v(j, "value", h);
			}), s;
		}
	})), m(H, u(n, {
		get when() {
			return S();
		},
		get children() {
			var e = pe();
			return e.addEventListener("drop", (e) => {
				e.preventDefault();
				let n = S();
				C(void 0), T(void 0), n && (A(n) === null ? t.ctx.run({
					op: "move_requirement",
					product: t.path,
					code: n,
					parent: null,
					before: null,
					renumber: !1
				}) : k({
					code: n,
					parent: null,
					before: null
				}));
			}), e.addEventListener("dragover", (e) => (e.preventDefault(), T(""))), f(() => w() === "", (t) => {
				e.classList.toggle("over", t);
			}), e;
		}
	}), re), m(H, u(n, {
		get when() {
			return !F().length;
		},
		get children() {
			var e = me(), t = e.firstChild.nextSibling;
			return t.nextSibling, m(e, () => i() || c() || p() || b() ? " match" : " yet", t), e;
		}
	}), ie), m(V, u(n, {
		get when() {
			return B();
		},
		children: (e) => u(Ue, {
			get ctx() {
				return t.ctx;
			},
			get path() {
				return t.path;
			},
			get r() {
				return e();
			},
			get fq() {
				return R(e().code);
			},
			onClose: () => t.select(void 0)
		})
	}), null), f(() => ({
		e: b(),
		t: i(),
		a: c(),
		o: p()
	}), ({ e, t, a: n, o: r }, i) => {
		W.value = e ?? "", v(G, "value", t), v(K, "value", n), v(q, "value", r);
	}), V;
}
function Ue(t) {
	let r = () => t.r, [i, a] = o(!1), s = (e) => t.ctx.run({
		op: "update_requirement",
		product: t.path,
		code: r().code,
		...e
	}), c = () => X(t.ctx.project().product, t.path), l = () => (c()?.use_cases ?? []).filter((e) => (e.requirements ?? []).includes(r().code)), d = () => ue(t.ctx.project().product, t.path), [p, h] = o(!1);
	var g = Te(), y = g.firstChild, b = y.firstChild, x = b.nextSibling.nextSibling, S = x.nextSibling, C = y.nextSibling, w = C.nextSibling, T = w.firstChild.nextSibling, D = T.nextSibling.nextSibling, O = D.nextSibling.nextSibling, k = O.nextSibling.nextSibling, A = k.nextSibling.nextSibling, j = w.nextSibling, M = j.firstChild.firstChild.nextSibling, N = j.nextSibling;
	N.firstChild;
	var P = N.nextSibling, F = P.firstChild.nextSibling, I = P.nextSibling;
	I.firstChild;
	var L = I.nextSibling, R = L.firstChild.nextSibling, z = R.nextSibling;
	return m(b, () => t.fq), x._$$click = (e) => {
		let n = e.currentTarget;
		n.dataset.armed ? (t.ctx.run({
			op: "delete_requirement",
			product: t.path,
			code: r().code
		}), t.onClose()) : (n.dataset.armed = "1", n.textContent = "Delete with sub-requirements?", setTimeout(() => {
			delete n.dataset.armed, n.textContent = "Delete";
		}, 3e3));
	}, S._$$click = () => t.onClose(), C.addEventListener("change", (e) => e.currentTarget.value.trim() && void s({ title: e.currentTarget.value })), C._$$keydown = (e) => e.key === "Enter" && (e.preventDefault(), e.currentTarget.blur()), T.addEventListener("change", (e) => void s({ type: e.currentTarget.value })), m(T, u(e, {
		each: se,
		children: (e) => (() => {
			var t = Q();
			return t.value = e, m(t, e), t;
		})()
	})), D.addEventListener("change", (e) => void s({ priority: e.currentTarget.value })), m(D, u(e, {
		each: ce,
		children: (e) => (() => {
			var t = Q();
			return t.value = e, m(t, e), t;
		})()
	})), O.addEventListener("change", (e) => void s({ status: e.currentTarget.value })), m(O, u(e, {
		each: J,
		children: (e) => (() => {
			var t = Q();
			return t.value = e, m(t, e), t;
		})()
	})), k.addEventListener("change", (e) => void s({ source: e.currentTarget.value })), A.addEventListener("change", (e) => void s({ tags: e.currentTarget.value.split(",").map((e) => e.trim()).filter(Boolean) })), M._$$click = () => a(!i()), m(M, () => i() ? "Done" : "Edit"), m(j, u(n, {
		get when() {
			return i() || !r().description;
		},
		get fallback() {
			var e = Ee();
			return e._$$dblclick = () => a(!0), f(() => E(r().description ?? ""), (t) => {
				e.innerHTML = t;
			}), e;
		},
		get children() {
			var e = Ce();
			return e.addEventListener("change", (e) => void s({ description: e.currentTarget.value })), f(() => r().description ?? "", (t) => {
				e.value = t ?? "";
			}), e;
		}
	}), null), m(N, u(We, {
		get items() {
			return r().acceptance ?? [];
		},
		placeholder: "Given … when … then …",
		onChange: (e) => void s({ acceptance: e })
	}), null), F.addEventListener("change", (e) => void s({ rationale: e.currentTarget.value })), m(I, u(n, {
		get when() {
			return l().length;
		},
		get fallback() {
			return De();
		},
		get children() {
			return u(e, {
				get each() {
					return l();
				},
				children: (e) => (() => {
					var n = Oe(), r = n.firstChild, i = r.nextSibling;
					return n._$$click = () => t.ctx.open(t.path, "use-cases", e.code), m(n, () => e.code, r), m(n, () => e.title, i), n;
				})()
			});
		}
	}), null), m(g, u(Ge, {
		get ctx() {
			return t.ctx;
		},
		get fq() {
			return t.fq;
		}
	}), L), m(L, u(e, {
		get each() {
			return r().issues ?? [];
		},
		children: (e) => {
			let n = () => ze(t.ctx, t.path, e);
			var r = ke(), i = r.firstChild;
			return m(r, u(Be, {
				get ctx() {
					return t.ctx;
				},
				get path() {
					return t.path;
				},
				id: e
			}), i), m(i, () => n()?.title ?? ""), r;
		}
	}), R), m(L, u(n, {
		get when() {
			return d();
		},
		get fallback() {
			return Ae();
		},
		get children() {
			var e = we();
			return e._$$click = async () => {
				h(!0), await t.ctx.post("issue", {
					product: t.path,
					code: r().code
				}), h(!1);
			}, m(e, () => p() ? "Creating…" : "Create issue"), f(() => p(), (t) => {
				_(e, "disabled", t);
			}), e;
		}
	}), z), f(() => ({
		e: r().title,
		t: r().type,
		a: r().priority,
		o: r().status,
		i: r().source ?? "",
		n: (r().tags ?? []).join(", "),
		s: r().rationale ?? ""
	}), ({ e, t, a: n, o: r, i, n: a, s: o }, s) => {
		C.value = e ?? "", v(T, "value", t), v(D, "value", n), v(O, "value", r), k.value = i ?? "", A.value = a ?? "", F.value = o ?? "";
	}), g;
}
function We(t) {
	var n = je(), r = n.firstChild;
	return m(n, u(e, {
		get each() {
			return t.items;
		},
		children: (e, n) => (() => {
			var r = Me(), i = r.firstChild.nextSibling, a = i.nextSibling;
			return i.addEventListener("change", (e) => {
				let r = e.currentTarget.value.trim();
				t.onChange(r ? t.items.map((e, t) => t === n() ? r : e) : t.items.filter((e, t) => t !== n()));
			}), i.value = e ?? "", a._$$click = () => t.onChange(t.items.filter((e, t) => t !== n())), r;
		})()
	}), r), r._$$keydown = (e) => {
		e.key === "Enter" && e.currentTarget.value.trim() && (t.onChange([...t.items, e.currentTarget.value.trim()]), e.currentTarget.value = "");
	}, f(() => `+ ${t.placeholder ?? "Add"}`, (e) => {
		_(r, "placeholder", e);
	}), n;
}
function Ge(t) {
	let [r, i] = o(), [a, s] = o({}), [c, d] = o(!1), p = async () => {
		let e = await t.ctx.sdk.fetch(`/p/projects/history?path=${encodeURIComponent(t.ctx.path)}&key=${encodeURIComponent(t.fq)}`);
		if (!e.ok) return i([]);
		let n = await e.json();
		s(n.people ?? {}), i(n.folder ? [] : n.entries);
	};
	var g = Ne(), _ = g.firstChild.firstChild.nextSibling;
	return _._$$click = () => {
		let e = !c();
		d(e), e && p();
	}, m(_, () => c() ? "Hide" : "Show"), m(g, u(n, {
		get when() {
			return c();
		},
		get children() {
			return u(n, {
				get when() {
					return r();
				},
				get fallback() {
					return Pe();
				},
				children: (t) => u(n, {
					get when() {
						return t().length;
					},
					get fallback() {
						return Ie();
					},
					get children() {
						var n = Fe();
						return m(n, u(e, {
							get each() {
								return t();
							},
							children: (t) => (() => {
								var n = Le(), r = n.firstChild, i = r.nextSibling, o = i.firstChild.nextSibling, s = o.nextSibling.nextSibling, c = s.nextSibling;
								return m(r, (() => {
									var e = h(() => t.op === "present");
									return () => e() ? "existed" : t.op;
								})()), m(i, () => t.seq, o), m(i, () => new Date(t.at).toLocaleString(), s), m(i, (() => {
									var e = h(() => !!t.author);
									return () => e() ? ` · ${a()[t.author] ?? "someone"}` : t.source === "projects" ? " · from its issues" : "";
								})(), c), m(n, u(e, {
									get each() {
										return t.details;
									},
									children: (e) => (() => {
										var t = Re();
										return m(t, e), t;
									})()
								}), null), f(() => `pj-hist-op ${t.op}`, (e, t) => {
									l(r, e, t);
								}), n;
							})()
						})), n;
					}
				})
			});
		}
	}), null), g;
}
d([
	"click",
	"input",
	"keydown",
	"dblclick"
]);
// src/Views.tsx
var Ke = /* @__PURE__ */ b("<div class=pj-warn>Mandatory requirements no use case covers: "), qe = /* @__PURE__ */ b("<button type=button class=\"pj-danger pj-gap\">Delete product"), Je = /* @__PURE__ */ b("<div class=pj-overview><div class=pj-props><label>Name</label><input><label>Key</label><input class=pj-key-input title=\"Prefixes every code: changing it changes fully-qualified codes\"><label>Description</label><textarea rows=3></textarea><label>Issue board</label><div><input><div class=\"pj-muted pj-small\">A .kanban file; created on the first issue if it does not exist.</div></div></div><div class=pj-stats><div class=pj-stat><b></b><span>requirements</span></div><div class=pj-stat><b>%</b><span>covered by use cases</span><div class=pj-bar><div></div></div></div><div class=pj-stat><b></b><span>with issues</span></div><div class=pj-stat><b></b><span>implemented</span></div></div><div class=pj-row><button type=button class=pj-primary title=\"A card for every approved mandatory requirement without one\">Create issues for <!> approved mandatory requirement<!></button></div><!><!>"), Ye = /* @__PURE__ */ b("<button type=button class=pj-uc-chip>"), Xe = /* @__PURE__ */ b("<section class=\"pj-section pj-baselines\"><h4>Baselines</h4><div class=pj-row><input placeholder=\"Baseline name, e.g. v1.0 sign-off\"><button type=button class=pj-primary>Save baseline</button></div><!><!>"), Ze = /* @__PURE__ */ b("<div class=pj-baseline><b></b><span class=pj-muted>v<!> · <!></span><button type=button class=pj-link>Compare with now"), Qe = /* @__PURE__ */ b("<div class=pj-changes><div class=pj-muted>Since <b></b>: <!> change<!>"), $e = /* @__PURE__ */ b("<div><span class=pj-hist-op></span> <span class=pj-code></span> <!><!>"), et = /* @__PURE__ */ b("<div class=pj-hist-detail>"), tt = /* @__PURE__ */ b("<div class=pj-props><label>All issues done</label><span>set <select></select></span><label>…when it is</label><div class=pj-chips></div><label>An issue reopens</label><span>set <select>"), nt = /* @__PURE__ */ b("<section class=\"pj-section pj-sync-settings\"><h4>Status from issues</h4><label class=pj-check><input type=checkbox>Requirements follow their issues on the board"), rt = /* @__PURE__ */ b("<option>"), it = /* @__PURE__ */ b("<button type=button class=pj-chip>"), at = /* @__PURE__ */ b("<div class=pj-actors><table class=pj-table><thead><tr><th>Name</th><th>Kind</th><th>Persona</th><th></th></tr></thead><tbody><!><!></tbody></table><form class=pj-row><input name=name placeholder=\"New actor\"><select name=kind><option value=human>human</option><option value=system>system</option></select><button type=submit>Add"), ot = /* @__PURE__ */ b("<tr><td><input class=pj-inline></td><td><select><option value=human>human</option><option value=system>system</option></select></td><td><input class=pj-inline placeholder=\"Who they are\"></td><td><button type=button class=pj-icon title=Remove>✕"), st = /* @__PURE__ */ b("<tr class=pj-inherited><td></td><td></td><td class=pj-muted>from a parent product</td><td>"), ct = /* @__PURE__ */ b("<div class=pj-diagram><p class=\"pj-muted pj-small\">Drawn from the use cases: actors on each side, «include» and «extend» between cases. Paste the source into a document as a <code>```usecase</code> block to keep a snapshot.</p><div class=diagram-usecase></div><details class=pj-source><summary>Source</summary><pre>"), lt = /* @__PURE__ */ b("<table class=\"pj-table pj-matrix\"><thead><tr><th>Requirement</th><th>Issues</th></tr></thead><tbody>"), ut = /* @__PURE__ */ b("<p class=pj-warn>Highlighted rows: mandatory requirements no use case covers."), dt = /* @__PURE__ */ b("<div class=pj-matrix-wrap><div class=pj-stats></div><!><!>"), ft = /* @__PURE__ */ b("<div class=pj-stat><b>%</b><span> · <!>/<!> covered</span><div class=pj-bar><div>"), pt = /* @__PURE__ */ b("<p class=pj-muted>No requirements in <!>."), mt = /* @__PURE__ */ b("<th class=pj-matrix-uc><button type=button class=pj-link>"), ht = /* @__PURE__ */ b("<span class=pj-ok>✓ done"), gt = /* @__PURE__ */ b("<tr><td><button type=button class=\"pj-link pj-code\"></button> <span></span></td><td><!><!>"), _t = /* @__PURE__ */ b("<td class=pj-cell><button type=button class=pj-cell-btn>");
function vt(e, t) {
	let n = X(e.project().product, t), r = Z(n?.requirements ?? []).map((e) => e.r).filter((e) => e.status !== "rejected"), i = new Set((n?.use_cases ?? []).flatMap((e) => e.requirements ?? [])), a = r.filter((e) => i.has(e.code)).length, o = r.filter((e) => e.priority === "mandatory" && !i.has(e.code)), s = r.filter((e) => (e.issues ?? []).length).length, c = r.filter((e) => e.status === "implemented" || e.status === "verified").length;
	return {
		total: r.length,
		covered: a,
		pct: r.length ? Math.round(100 * a / r.length) : 0,
		uncoveredMandatory: o,
		withIssues: s,
		implemented: c
	};
}
function yt(t) {
	let r = () => X(t.ctx.project().product, t.path), i = (e) => t.ctx.run({
		op: "update_product",
		product: t.path,
		...e
	}), a = () => vt(t.ctx, t.path), o = () => r().board ? void 0 : ue(t.ctx.project().product, t.path), s = () => Y(t.ctx.project().product).filter((e) => e.path.startsWith(t.path)).flatMap((e) => Z(e.product.requirements).filter(({ r: e }) => e.status === "approved" && e.priority === "mandatory" && !(e.issues ?? []).length));
	var c = Je(), l = c.firstChild, d = l.firstChild.nextSibling, p = d.nextSibling.nextSibling, h = p.nextSibling.nextSibling, g = h.nextSibling.nextSibling.firstChild, v = l.nextSibling, b = v.firstChild, x = b.firstChild, S = b.nextSibling, C = S.firstChild, w = C.firstChild, T = C.nextSibling.nextSibling.firstChild, E = S.nextSibling, D = E.firstChild, O = E.nextSibling.firstChild, k = v.nextSibling, A = k.firstChild, j = A.firstChild.nextSibling, M = j.nextSibling.nextSibling, N = k.nextSibling, P = N.nextSibling;
	return d.addEventListener("change", (e) => void i({ name: e.currentTarget.value })), p.addEventListener("change", (e) => void i({ key: e.currentTarget.value })), h.addEventListener("change", (e) => void i({ description: e.currentTarget.value })), g.addEventListener("change", (e) => void i({ board: e.currentTarget.value.trim() })), m(x, () => a().total), m(C, () => a().pct, w), m(D, () => a().withIssues), m(O, () => a().implemented), m(c, u(n, {
		get when() {
			return a().uncoveredMandatory.length;
		},
		get children() {
			var n = Ke();
			return n.firstChild, m(n, u(e, {
				get each() {
					return a().uncoveredMandatory;
				},
				children: (e) => (() => {
					var n = Ye();
					return n._$$click = () => t.ctx.open(t.path, "requirements", e.code), m(n, () => e.code), n;
				})()
			}), null), n;
		}
	}), k), A._$$click = () => void t.ctx.post("issues", { product: t.path }), m(A, () => s().length, j), m(A, () => s().length === 1 ? "" : "s", M), m(c, u(n, {
		get when() {
			return t.path === t.ctx.project().product.key;
		},
		get children() {
			return [u(xt, { get ctx() {
				return t.ctx;
			} }), u(bt, { get ctx() {
				return t.ctx;
			} })];
		}
	}), N), m(c, u(n, {
		get when() {
			return t.path !== t.ctx.project().product.key;
		},
		get children() {
			var e = qe();
			return e._$$click = (e) => {
				let n = e.currentTarget;
				n.dataset.armed ? (t.ctx.run({
					op: "delete_product",
					product: t.path
				}), t.ctx.open(t.ctx.project().product.key, "overview")) : (n.dataset.armed = "1", n.textContent = "Delete it with its requirements and use cases?", setTimeout(() => {
					delete n.dataset.armed, n.textContent = "Delete product";
				}, 3e3));
			}, e;
		}
	}), P), f(() => ({
		e: r().name,
		t: r().key,
		a: r().description ?? "",
		o: r().board ?? "",
		i: o() ? `Inherited: ${o()}` : "/Boards/Product.kanban",
		n: `${a().pct}%`,
		s: !s().length || !ue(t.ctx.project().product, t.path)
	}), ({ e, t, a: n, o: r, i, n: a, s: o }, s) => {
		d.value = e ?? "", p.value = t ?? "", h.value = n ?? "", g.value = r ?? "", i !== s?.i && _(g, "placeholder", i), a !== s?.n && y(T, "width", a), o !== s?.s && _(A, "disabled", o);
	}), c;
}
function bt(t) {
	let r = t.ctx.sdk.client, [i, a] = o([]), [s, c] = o(""), [d, p] = o(), h = async () => {
		let e = await r.versions(t.ctx.path).catch(() => ({ versions: [] }));
		a(e.versions.filter((e) => e.pinned && e.label));
	};
	h();
	let g = async () => {
		let e = s().trim() || `Baseline ${i().length + 1}`, n = [...(await r.versions(t.ctx.path)).versions].sort((e, t) => t.seq - e.seq)[0];
		n && (await r.versionMeta(n.id, {
			label: e,
			pinned: !0
		}), c(""), await h());
	}, _ = async (e) => {
		let [n, i] = await Promise.all([r.versionText(e.id), r.read(t.ctx.path).then((e) => e.text())]), a = await r.structuralDiff(t.ctx.path.split("/").pop() ?? "x.sproj", n, i) ?? [];
		p({
			label: e.label ?? `v${e.seq}`,
			items: a
		});
	};
	var v = Xe(), y = v.firstChild.nextSibling, b = y.firstChild, x = b.nextSibling, S = y.nextSibling, C = S.nextSibling;
	return b._$$input = (e) => c(e.currentTarget.value), x._$$click = () => void g(), m(v, u(e, {
		get each() {
			return i();
		},
		children: (e) => (() => {
			var t = Ze(), n = t.firstChild, r = n.nextSibling, i = r.firstChild.nextSibling, a = i.nextSibling.nextSibling, o = r.nextSibling;
			return m(n, () => e.label), m(r, () => e.seq, i), m(r, () => new Date(e.created_at).toLocaleDateString(), a), o._$$click = () => void _(e), t;
		})()
	}), S), m(v, u(n, {
		get when() {
			return d();
		},
		children: (t) => (() => {
			var n = Qe(), r = n.firstChild, i = r.firstChild.nextSibling, a = i.nextSibling.nextSibling, o = a.nextSibling.nextSibling;
			return m(i, () => t().label), m(r, () => t().items.length, a), m(r, () => t().items.length === 1 ? "" : "s", o), m(n, u(e, {
				get each() {
					return t().items;
				},
				children: (t) => (() => {
					var n = $e(), r = n.firstChild, i = r.nextSibling.nextSibling, a = i.nextSibling.nextSibling, o = a.nextSibling;
					return m(r, () => t.op), m(i, () => t.key), m(n, () => t.title, a), m(n, u(e, {
						get each() {
							return t.details ?? [];
						},
						children: (e) => (() => {
							var t = et();
							return m(t, e), t;
						})()
					}), o), f(() => `pj-change ${t.op}`, (e, t) => {
						l(n, e, t);
					}), n;
				})()
			}), null), n;
		})()
	}), C), f(() => s(), (e) => {
		b.value = e ?? "";
	}), v;
}
function xt(t) {
	let r = () => t.ctx.project().sync ?? oe, i = (e) => t.ctx.run({
		op: "set_sync",
		...r(),
		...e
	});
	var a = nt(), o = a.firstChild.nextSibling.firstChild;
	return o.addEventListener("change", (e) => void i({ enabled: e.currentTarget.checked })), m(a, u(n, {
		get when() {
			return r().enabled;
		},
		get children() {
			var t = tt(), n = t.firstChild.nextSibling, a = n.firstChild.nextSibling, o = n.nextSibling.nextSibling, s = o.nextSibling.nextSibling.firstChild.nextSibling;
			return a.addEventListener("change", (e) => void i({ done: e.currentTarget.value })), m(a, u(e, {
				each: J,
				children: (e) => (() => {
					var t = rt();
					return t.value = e, m(t, e), t;
				})()
			})), m(o, u(e, {
				each: J,
				children: (e) => (() => {
					var t = it();
					return t._$$click = () => void i({ from: r().from.includes(e) ? r().from.filter((t) => t !== e) : [...r().from, e] }), m(t, e), f(() => !!r().from.includes(e), (e) => {
						t.classList.toggle("on", e);
					}), t;
				})()
			})), s.addEventListener("change", (e) => void i({ reopened: e.currentTarget.value })), m(s, u(e, {
				each: J,
				children: (e) => (() => {
					var t = rt();
					return t.value = e, m(t, e), t;
				})()
			})), f(() => ({
				e: r().done,
				t: r().reopened
			}), ({ e, t }, n) => {
				v(a, "value", e), v(s, "value", t);
			}), t;
		}
	}), null), f(() => r().enabled, (e) => {
		o.checked = e;
	}), a;
}
function St(t) {
	let n = () => X(t.ctx.project().product, t.path)?.actors ?? [], r = () => le(t.ctx.project().product, t.path).filter((e) => !n().some((t) => t.id === e.id)), i = (e) => t.ctx.run({
		op: "set_actor",
		product: t.path,
		...e
	});
	var a = at(), o = a.firstChild, s = o.firstChild.nextSibling, c = s.firstChild, l = c.nextSibling, d = o.nextSibling;
	return m(s, u(e, {
		get each() {
			return n();
		},
		children: (e) => (() => {
			var n = ot(), r = n.firstChild, a = r.firstChild, o = r.nextSibling, s = o.firstChild, c = o.nextSibling, l = c.firstChild, u = c.nextSibling.firstChild;
			return a.addEventListener("change", (t) => void i({
				id: e.id,
				name: t.currentTarget.value
			})), s.addEventListener("change", (t) => void i({
				id: e.id,
				name: e.name,
				kind: t.currentTarget.value
			})), l.addEventListener("change", (t) => void i({
				id: e.id,
				name: e.name,
				persona: t.currentTarget.value
			})), u._$$click = () => void t.ctx.run({
				op: "delete_actor",
				product: t.path,
				id: e.id
			}), f(() => ({
				e: e.name,
				t: e.kind,
				a: e.persona ?? ""
			}), ({ e, t, a: n }, r) => {
				a.value = e ?? "", v(s, "value", t), l.value = n ?? "";
			}), n;
		})()
	}), c), m(s, u(e, {
		get each() {
			return r();
		},
		children: (e) => (() => {
			var t = st(), n = t.firstChild, r = n.nextSibling;
			return m(n, () => e.name), m(r, () => e.kind), t;
		})()
	}), l), d.addEventListener("submit", (e) => {
		e.preventDefault();
		let t = new FormData(e.currentTarget), n = String(t.get("name") ?? "").trim();
		n && i({
			id: "",
			name: n,
			kind: String(t.get("kind"))
		}), e.currentTarget.reset();
	}), a;
}
function Ct(e, t) {
	let n = X(e.project().product, t);
	if (!n) return "";
	let r = le(e.project().product, t), i = (e) => r.find((t) => t.id === e)?.name ?? e, a = (e) => {
		let t = n.use_cases.find((t) => t.code === e);
		return t ? `${t.code} ${t.title}`.replace(/[:\n]/g, " ") : e;
	}, o = new Set(n.use_cases.flatMap((e) => e.actors)), s = [`system: ${n.name}`];
	for (let e of r.filter((e) => o.has(e.id))) s.push(`actor ${i(e.id)}`);
	for (let e of n.use_cases) {
		for (let t of e.actors) s.push(`${i(t)} -> ${a(e.code)}`);
		e.actors.length || (e.includes ?? []).length || (e.extends ?? []).length || s.push(`usecase ${a(e.code)}`);
	}
	for (let e of n.use_cases) {
		for (let t of e.includes ?? []) s.push(`${a(e.code)} ..> ${a(t)} : include`);
		for (let t of e.extends ?? []) s.push(`${a(e.code)} ..> ${a(t)} : extend`);
	}
	return s.join("\n");
}
function wt(e) {
	let t, n = a(() => Ct(e.ctx, e.path));
	i(n, (e) => {
		t && ae(t, e);
	});
	var r = ct(), o = r.firstChild.nextSibling, s = o.nextSibling.firstChild.nextSibling;
	return g(() => (e) => (t = e, ae(e, n())), o), m(s, n), r;
}
function Tt(t) {
	let r = () => X(t.ctx.project().product, t.path), i = () => r()?.use_cases ?? [], a = () => Z(r()?.requirements ?? []), o = () => vt(t.ctx, t.path), s = (e, n) => {
		let r = i().find((t) => t.code === e).requirements ?? [];
		t.ctx.run({
			op: "update_use_case",
			product: t.path,
			code: e,
			requirements: r.includes(n) ? r.filter((e) => e !== n) : [...r, n]
		});
	};
	var c = dt(), d = c.firstChild, p = d.nextSibling, g = p.nextSibling;
	return m(d, u(e, {
		get each() {
			return Y(t.ctx.project().product).filter((e) => e.path.startsWith(t.path));
		},
		children: (e) => {
			let n = () => vt(t.ctx, e.path);
			var r = ft(), i = r.firstChild, a = i.firstChild, o = i.nextSibling, s = o.firstChild, c = s.nextSibling, l = c.nextSibling.nextSibling;
			l.nextSibling;
			var u = o.nextSibling.firstChild;
			return m(i, () => n().pct, a), m(o, () => e.path, s), m(o, () => n().covered, c), m(o, () => n().total, l), f(() => `${n().pct}%`, (e) => {
				y(u, "width", e);
			}), r;
		}
	})), m(c, u(n, {
		get when() {
			return a().length;
		},
		get fallback() {
			var e = pt(), n = e.firstChild.nextSibling;
			return n.nextSibling, m(e, () => t.path, n), e;
		},
		get children() {
			var r = lt(), o = r.firstChild, c = o.firstChild, d = c.firstChild.nextSibling, p = o.nextSibling;
			return m(c, u(e, {
				get each() {
					return i();
				},
				children: (e) => (() => {
					var n = mt(), r = n.firstChild;
					return r._$$click = () => t.ctx.open(t.path, "use-cases", e.code), m(r, () => e.code), f(() => e.title, (e) => {
						_(n, "title", e);
					}), n;
				})()
			}), d), m(p, u(e, {
				get each() {
					return a();
				},
				children: ({ r, depth: a }) => {
					let o = () => r.priority === "mandatory" && !i().some((e) => (e.requirements ?? []).includes(r.code));
					var c = gt(), d = c.firstChild, p = d.firstChild, g = p.nextSibling.nextSibling, v = d.nextSibling, b = v.firstChild, x = b.nextSibling;
					return y(d, "padding-left", `${a * 16 + 6}px`), p._$$click = () => t.ctx.open(t.path, "requirements", r.code), m(p, () => r.code), m(d, () => r.title, g), m(g, () => r.priority[0].toUpperCase()), m(c, u(e, {
						get each() {
							return i();
						},
						children: (e) => (() => {
							var t = _t(), n = t.firstChild;
							return n._$$click = () => s(e.code, r.code), m(n, () => (e.requirements ?? []).includes(r.code) ? "✓" : ""), f(() => ({
								e: !!(e.requirements ?? []).includes(r.code),
								t: `${e.code} covers ${r.code}`
							}), ({ e, t }, r) => {
								e !== r?.e && n.classList.toggle("on", e), t !== r?.t && _(n, "aria-label", t);
							}), t;
						})()
					}), v), m(v, u(e, {
						get each() {
							return r.issues ?? [];
						},
						children: (e) => u(Be, {
							get ctx() {
								return t.ctx;
							},
							get path() {
								return t.path;
							},
							id: e
						})
					}), b), m(v, u(n, {
						get when() {
							return h(() => !!(r.issues ?? []).length)() ? (r.issues ?? []).every((e) => ze(t.ctx, t.path, e)?.done) : (r.issues ?? []).length;
						},
						get children() {
							return ht();
						}
					}), x), f(() => ({
						e: !!o(),
						t: `pj-badge-s pr-${r.priority}`
					}), ({ e, t }, n) => {
						e !== n?.e && c.classList.toggle("uncovered", e), l(g, t, n?.t);
					}), c;
				}
			})), r;
		}
	}), p), m(c, u(n, {
		get when() {
			return o().uncoveredMandatory.length;
		},
		get children() {
			return ut();
		}
	}), g), c;
}
d(["click", "input"]);
// src/UseCases.tsx
var Et = /* @__PURE__ */ b("<p class=pj-muted>No use cases yet."), Dt = /* @__PURE__ */ b("<div class=pj-split><div class=pj-uc-list><button type=button class=pj-primary>+ Use case</button><!><!>"), Ot = /* @__PURE__ */ b("<button type=button class=pj-uc-item><span class=pj-code></span> <span class=pj-uc-meta> steps · <!> reqs"), kt = /* @__PURE__ */ b("<span class=pj-muted>Add actors in the Actors tab."), At = /* @__PURE__ */ b("<div class=pj-uc-editor><div class=pj-uc-head><span class=pj-code>.<!></span><span class=pj-grow></span><button type=button class=pj-danger>Delete</button></div><input class=pj-uc-title><div class=pj-props><label>Goal</label><input placeholder=\"What the primary actor wants\"><label>Actors</label><div class=pj-chips><!><!></div></div><section class=pj-section><h4>Preconditions</h4></section><section class=pj-section><h4>Main success scenario</h4></section><!><section class=pj-section><h4>Postconditions</h4></section><section class=pj-section><h4>Covers requirements</h4><div class=pj-chips></div></section><section class=pj-section><h4>«include» / «extend»</h4><div class=pj-props><label>Includes</label><div class=pj-chips></div><label>Extends</label><div class=pj-chips></div></div></section><section class=pj-section><h4>Activity diagram</h4></section><section class=pj-section><h4>Attached diagram</h4><input class=pj-wide placeholder=\"A file in this workspace: /Diagrams/borrow.svg, .png, .usecase, .plot, .chart\">"), jt = /* @__PURE__ */ b("<button type=button class=pj-chip> <!>"), Mt = /* @__PURE__ */ b("<button type=button class=pj-chip>"), Nt = /* @__PURE__ */ b("<ol class=pj-steps><li class=\"pj-step pj-step-add\"><span class=pj-step-n></span><input placeholder=\"+ Add a step (Enter)\">"), Pt = /* @__PURE__ */ b("<li class=pj-step><span class=pj-step-n></span><select aria-label=Actor><option value=system>System</option></select><input placeholder=\"does what\"><button type=button class=pj-icon title=Up>↑</button><button type=button class=pj-icon title=Down>↓</button><button type=button class=pj-icon title=Remove>✕"), Ft = /* @__PURE__ */ b("<option>"), It = /* @__PURE__ */ b("<section class=pj-section><h4><button type=button class=pj-link>+ Add"), Lt = /* @__PURE__ */ b("<select><option value>— ends"), Rt = /* @__PURE__ */ b("<div class=pj-branch><div class=pj-branch-head><b></b>at step<select></select><input class=pj-grow placeholder=when…><button type=button class=pj-icon title=Remove>✕"), zt = /* @__PURE__ */ b("<p class=pj-error>"), Bt = /* @__PURE__ */ b("<img>"), Vt = /* @__PURE__ */ b("<div class=pj-attached><!><div class=diagram-usecase></div><button type=button class=pj-link>Open "), Ht = /* @__PURE__ */ b("<div class=pj-activity-host>");
function Ut(t) {
	let r = () => X(t.ctx.project().product, t.path), i = () => r()?.use_cases.find((e) => e.code === t.selected) ?? r()?.use_cases[0], a = async () => {
		let e = await t.ctx.run({
			op: "add_use_case",
			product: t.path,
			title: "New use case"
		});
		e[0]?.code && t.select(e[0].code);
	};
	var o = Dt(), s = o.firstChild, c = s.firstChild, l = c.nextSibling, d = l.nextSibling;
	return c._$$click = () => void a(), m(s, u(e, {
		get each() {
			return r()?.use_cases ?? [];
		},
		children: (e) => (() => {
			var n = Ot(), r = n.firstChild, a = r.nextSibling.nextSibling, o = a.firstChild, s = o.nextSibling;
			return s.nextSibling, n._$$click = () => t.select(e.code), m(r, () => e.code), m(n, () => e.title, a), m(a, () => (e.flow ?? []).length, o), m(a, () => (e.requirements ?? []).length, s), f(() => i()?.code === e.code, (e) => {
				n.classList.toggle("on", e);
			}), n;
		})()
	}), l), m(s, u(n, {
		get when() {
			return !(r()?.use_cases ?? []).length;
		},
		get children() {
			return Et();
		}
	}), d), m(o, u(n, {
		get when() {
			return i();
		},
		children: (e) => u(Wt, {
			get ctx() {
				return t.ctx;
			},
			get path() {
				return t.path;
			},
			get uc() {
				return e();
			}
		})
	}), null), o;
}
function Wt(t) {
	let r = () => t.uc, i = (e) => t.ctx.run({
		op: "update_use_case",
		product: t.path,
		code: r().code,
		...e
	}), a = () => le(t.ctx.project().product, t.path), o = () => X(t.ctx.project().product, t.path), s = () => Z(o()?.requirements ?? []), c = () => (o()?.use_cases ?? []).filter((e) => e.code !== r().code), l = (e, t) => (e ?? []).includes(t) ? (e ?? []).filter((e) => e !== t) : [...e ?? [], t], d = () => r().flow ?? [], p = (e) => e === "system" ? "System" : a().find((t) => t.id === e)?.name ?? e;
	var h = At(), g = h.firstChild, v = g.firstChild, y = v.firstChild, b = y.nextSibling, x = v.nextSibling.nextSibling, S = g.nextSibling, C = S.nextSibling, w = C.firstChild.nextSibling, T = w.nextSibling.nextSibling, E = T.firstChild, D = E.nextSibling, O = C.nextSibling;
	O.firstChild;
	var k = O.nextSibling;
	k.firstChild;
	var A = k.nextSibling, j = A.nextSibling;
	j.firstChild;
	var M = j.nextSibling, N = M.firstChild.nextSibling, P = M.nextSibling, F = P.firstChild.nextSibling.firstChild.nextSibling, I = F.nextSibling.nextSibling, L = P.nextSibling;
	L.firstChild;
	var R = L.nextSibling, z = R.firstChild.nextSibling;
	return m(v, () => t.path, y), m(v, () => r().code, b), x._$$click = (e) => {
		let n = e.currentTarget;
		n.dataset.armed ? t.ctx.run({
			op: "delete_use_case",
			product: t.path,
			code: r().code
		}) : (n.dataset.armed = "1", n.textContent = "Click again to delete", setTimeout(() => {
			delete n.dataset.armed, n.textContent = "Delete";
		}, 3e3));
	}, S.addEventListener("change", (e) => e.currentTarget.value.trim() && void i({ title: e.currentTarget.value.trim() })), w.addEventListener("change", (e) => void i({ goal: e.currentTarget.value })), m(T, u(e, {
		get each() {
			return a();
		},
		children: (e) => (() => {
			var t = jt(), n = t.firstChild, a = n.nextSibling;
			return t._$$click = () => void i({ actors: l(r().actors, e.id) }), m(t, () => e.kind === "system" ? "⚙" : "👤", n), m(t, () => e.name, a), f(() => !!r().actors.includes(e.id), (e) => {
				t.classList.toggle("on", e);
			}), t;
		})()
	}), E), m(T, u(n, {
		get when() {
			return !a().length;
		},
		get children() {
			return kt();
		}
	}), D), m(O, u(We, {
		get items() {
			return r().preconditions ?? [];
		},
		placeholder: "Precondition",
		onChange: (e) => void i({ preconditions: e })
	}), null), m(k, u(Gt, {
		get steps() {
			return d();
		},
		get actors() {
			return a();
		},
		numbered: !0,
		onChange: (e) => void i({ flow: e })
	}), null), m(h, u(Kt, {
		title: "Alternative flows",
		prefix: "A",
		get list() {
			return r().alternative_flows ?? [];
		},
		get flowLength() {
			return d().length;
		},
		get actors() {
			return a();
		},
		rejoin: !0,
		onChange: (e) => void i({ alternative_flows: e })
	}), A), m(h, u(Kt, {
		title: "Extensions",
		prefix: "E",
		get list() {
			return r().extensions ?? [];
		},
		get flowLength() {
			return d().length;
		},
		get actors() {
			return a();
		},
		onChange: (e) => void i({ extensions: e })
	}), j), m(j, u(We, {
		get items() {
			return r().postconditions ?? [];
		},
		placeholder: "Postcondition",
		onChange: (e) => void i({ postconditions: e })
	}), null), m(N, u(e, {
		get each() {
			return s();
		},
		children: ({ r: e }) => (() => {
			var t = Mt();
			return t._$$click = () => void i({ requirements: l(r().requirements, e.code) }), m(t, () => e.code), f(() => ({
				e: !!(r().requirements ?? []).includes(e.code),
				t: e.title
			}), ({ e, t: n }, r) => {
				e !== r?.e && t.classList.toggle("on", e), n !== r?.t && _(t, "title", n);
			}), t;
		})()
	})), m(F, u(e, {
		get each() {
			return c();
		},
		children: (e) => (() => {
			var t = Mt();
			return t._$$click = () => void i({ includes: l(r().includes, e.code) }), m(t, () => e.code), f(() => ({
				e: !!(r().includes ?? []).includes(e.code),
				t: e.title
			}), ({ e, t: n }, r) => {
				e !== r?.e && t.classList.toggle("on", e), n !== r?.t && _(t, "title", n);
			}), t;
		})()
	})), m(I, u(e, {
		get each() {
			return c();
		},
		children: (e) => (() => {
			var t = Mt();
			return t._$$click = () => void i({ extends: l(r().extends, e.code) }), m(t, () => e.code), f(() => ({
				e: !!(r().extends ?? []).includes(e.code),
				t: e.title
			}), ({ e, t: n }, r) => {
				e !== r?.e && t.classList.toggle("on", e), n !== r?.t && _(t, "title", n);
			}), t;
		})()
	})), m(L, u(Yt, {
		get uc() {
			return r();
		},
		actorName: p
	}), null), z.addEventListener("change", (e) => {
		let t = e.currentTarget.value.trim();
		i({ diagram: t ? {
			kind: "custom",
			path: t.startsWith("/") ? t : "/" + t
		} : null });
	}), m(R, u(n, {
		get when() {
			return r().diagram?.path;
		},
		children: (e) => u(qt, {
			get ctx() {
				return t.ctx;
			},
			get path() {
				return e();
			}
		})
	}), null), f(() => ({
		e: r().title,
		t: r().goal ?? "",
		a: r().diagram?.path ?? ""
	}), ({ e, t, a: n }, r) => {
		S.value = e ?? "", w.value = t ?? "", z.value = n ?? "";
	}), h;
}
function Gt(t) {
	let n = (e, n) => t.onChange(t.steps.map((t, r) => r === e ? {
		...t,
		...n
	} : t)), r = (e, n) => {
		let r = [...t.steps], [i] = r.splice(e, 1);
		r.splice(e + n, 0, i), t.onChange(r);
	};
	var i = Nt(), a = i.firstChild, o = a.firstChild, s = o.nextSibling;
	return m(i, u(e, {
		get each() {
			return t.steps;
		},
		children: (i, a) => (() => {
			var o = Pt(), s = o.firstChild, c = s.nextSibling;
			c.firstChild;
			var l = c.nextSibling, d = l.nextSibling, p = d.nextSibling, h = p.nextSibling;
			return m(s, () => a() + 1), c.addEventListener("change", (e) => n(a(), { actor: e.currentTarget.value })), m(c, u(e, {
				get each() {
					return t.actors;
				},
				children: (e) => (() => {
					var t = Ft();
					return m(t, () => e.name), f(() => e.id, (e) => {
						t.value = e;
					}), t;
				})()
			}), null), l.addEventListener("change", (e) => n(a(), { action: e.currentTarget.value })), d._$$click = () => r(a(), -1), p._$$click = () => r(a(), 1), h._$$click = () => t.onChange(t.steps.filter((e, t) => t !== a())), f(() => ({
				e: i.actor,
				t: i.action,
				a: a() === 0,
				o: a() === t.steps.length - 1
			}), ({ e, t, a: n, o: r }, i) => {
				v(c, "value", e), l.value = t ?? "", n !== i?.a && _(d, "disabled", n), r !== i?.o && _(p, "disabled", r);
			}), o;
		})()
	}), a), m(o, () => t.steps.length + 1), s._$$keydown = (e) => {
		if (e.key === "Enter" && e.currentTarget.value.trim()) {
			let n = t.steps[t.steps.length - 1]?.actor, r = n === "system" ? t.actors[0]?.id ?? "system" : n ? "system" : t.actors[0]?.id ?? "system";
			t.onChange([...t.steps, {
				actor: r,
				action: e.currentTarget.value.trim()
			}]), e.currentTarget.value = "";
		}
	}, i;
}
function Kt(t) {
	let r = (e, n) => t.onChange(t.list.map((t, r) => r === e ? {
		...t,
		...n
	} : t)), i = () => {
		let e = 1;
		for (; t.list.some((n) => n.id === `${t.prefix}${e}`);) e++;
		return `${t.prefix}${e}`;
	}, a = () => Array.from({ length: Math.max(1, t.flowLength) }, (e, t) => t + 1);
	var o = It(), s = o.firstChild, c = s.firstChild;
	return m(s, () => t.title, c), c._$$click = () => t.onChange([...t.list, {
		id: i(),
		at_step: 1,
		condition: "",
		steps: [],
		rejoin: null
	}]), m(o, u(e, {
		get each() {
			return t.list;
		},
		children: (i, o) => (() => {
			var s = Rt(), c = s.firstChild, l = c.firstChild, d = l.nextSibling.nextSibling, p = d.nextSibling, h = p.nextSibling;
			return m(l, () => i.id), d.addEventListener("change", (e) => r(o(), { at_step: Number(e.currentTarget.value) })), m(d, u(e, {
				get each() {
					return a();
				},
				children: (e) => (() => {
					var t = Ft();
					return m(t, e), f(() => String(e), (e) => {
						t.value = e;
					}), t;
				})()
			})), p.addEventListener("change", (e) => r(o(), { condition: e.currentTarget.value })), m(c, u(n, {
				get when() {
					return t.rejoin;
				},
				get children() {
					return ["rejoins", (() => {
						var t = Lt();
						return t.firstChild, t.addEventListener("change", (e) => r(o(), { rejoin: e.currentTarget.value ? Number(e.currentTarget.value) : null })), m(t, u(e, {
							get each() {
								return a();
							},
							children: (e) => (() => {
								var t = Ft();
								return m(t, e), f(() => String(e), (e) => {
									t.value = e;
								}), t;
							})()
						}), null), f(() => i.rejoin == null ? "" : String(i.rejoin), (e) => {
							v(t, "value", e);
						}), t;
					})()];
				}
			}), h), h._$$click = () => t.onChange(t.list.filter((e, t) => t !== o())), m(s, u(Gt, {
				get steps() {
					return i.steps;
				},
				get actors() {
					return t.actors;
				},
				onChange: (e) => r(o(), { steps: e })
			}), null), f(() => ({
				e: String(i.at_step),
				t: i.condition
			}), ({ e, t }, n) => {
				v(d, "value", e), p.value = t ?? "";
			}), s;
		})()
	}), null), o;
}
function qt(e) {
	let t = () => e.path.split(".").pop()?.toLowerCase() ?? "", r = () => [
		"svg",
		"png",
		"jpg",
		"jpeg",
		"gif",
		"webp"
	].includes(t()), a, [s, c] = o("");
	i(() => e.path, (n) => {
		if (r() || !a) return;
		let i = {
			usecase: ae,
			plot: ee,
			chart: ne
		}[t()];
		i && (async () => {
			let t = await e.ctx.sdk.fetch(e.ctx.sdk.client.rawUrl(n));
			t.ok ? (c(""), i(a, await t.text())) : c(`Could not read ${n}`);
		})();
	});
	var l = Vt(), d = l.firstChild, p = d.nextSibling, h = p.nextSibling;
	return h.firstChild, m(l, u(n, {
		get when() {
			return s();
		},
		get children() {
			var e = zt();
			return m(e, s), e;
		}
	}), d), m(l, u(n, {
		get when() {
			return r();
		},
		get children() {
			var t = Bt();
			return t.addEventListener("error", () => c(`Could not load ${e.path}`)), f(() => ({
				e: e.ctx.sdk.client.rawUrl(e.path),
				t: `Diagram ${e.path}`
			}), ({ e, t: n }, r) => {
				e !== r?.e && _(t, "src", e), n !== r?.t && _(t, "alt", n);
			}), t;
		}
	}), p), g(() => (e) => a = e, p), h._$$click = () => A(e.ctx.sdk, e.path), m(h, () => e.path, null), l;
}
var Jt = "http://www.w3.org/2000/svg";
function $(e, t, n, r) {
	let i = document.createElementNS(Jt, e);
	for (let [e, n] of Object.entries(t)) i.setAttribute(e, String(n));
	return r !== void 0 && (i.textContent = r), n.append(i), i;
}
function Yt(e) {
	let t, [, n] = o(0);
	i(() => JSON.stringify([
		e.uc.flow,
		e.uc.alternative_flows,
		e.uc.extensions
	]), () => {
		r(), n((e) => e + 1);
	});
	let r = () => {
		if (!t) return;
		t.replaceChildren();
		let n = e.uc.flow ?? [];
		if (!n.length) {
			t.textContent = "Add steps to see the flow.";
			return;
		}
		let r = [...(e.uc.alternative_flows ?? []).map((e) => ({
			...e,
			alt: !0
		})), ...(e.uc.extensions ?? []).map((e) => ({
			...e,
			alt: !1
		}))], i = (e) => 70 + e * 72, a = r.reduce((e, t) => e + Math.max(1, t.steps.length) * 56 + 50, 0), o = Math.max(i(n.length) + 40, 40 + a + 20), s = r.length ? 660 : 300, c = $("svg", {
			viewBox: `0 0 ${s} ${o}`,
			class: "pj-activity",
			style: `max-width:${s}px`
		}, t);
		$("path", {
			d: "M0,0 L10,5 L0,10 Z",
			class: "pj-act-head"
		}, $("marker", {
			id: "pj-arrow",
			viewBox: "0 0 10 10",
			refX: 9,
			refY: 5,
			markerWidth: 8,
			markerHeight: 8,
			orient: "auto-start-reverse"
		}, $("defs", {}, c)));
		let l = (e, t, n, r, i = "") => {
			$("rect", {
				x: e,
				y: t,
				width: 230,
				height: 46,
				rx: 12,
				class: `pj-act-box ${i}`
			}, c), $("text", {
				x: e + 12,
				y: t + 18,
				class: "pj-act-who"
			}, c, r), $("text", {
				x: e + 12,
				y: t + 35,
				class: "pj-act-what"
			}, c, n.length > 34 ? n.slice(0, 33) + "…" : n);
		}, u = (e, t, n, r, i = !1) => $("path", {
			d: `M${e},${t} L${n},${r}`,
			class: `pj-act-line${i ? " dashed" : ""}`,
			"marker-end": "url(#pj-arrow)"
		}, c);
		$("circle", {
			cx: 145,
			cy: 40,
			r: 9,
			class: "pj-act-start"
		}, c), u(145, 49, 145, i(0) - 1), n.forEach((t, r) => {
			l(30, i(r), `${r + 1}. ${t.action}`, e.actorName(t.actor)), r < n.length - 1 && u(145, i(r) + 46, 145, i(r + 1) - 1);
		});
		let d = i(n.length) + 4;
		u(145, i(n.length - 1) + 46, 145, d - 11), $("circle", {
			cx: 145,
			cy: d,
			r: 10,
			class: "pj-act-end-ring"
		}, c), $("circle", {
			cx: 145,
			cy: d,
			r: 6,
			class: "pj-act-start"
		}, c);
		let f = 40;
		for (let t of r) {
			let r = i(Math.min(Math.max(t.at_step, 1), n.length) - 1) + 23;
			$("text", {
				x: 410,
				y: f + 12,
				class: "pj-act-cond"
			}, c, `${t.id}: ${t.condition || "(condition)"}`);
			let a = t.steps.length ? t.steps : [{
				actor: "",
				action: "…"
			}];
			a.forEach((n, i) => {
				let a = f + 22 + i * 56;
				l(410, a, n.action, n.actor ? e.actorName(n.actor) : "", t.alt ? "alt" : "ext"), i === 0 && $("path", {
					d: `M260,${r} C330,${r} 340,${a + 23} 410,${a + 23}`,
					class: "pj-act-line",
					"marker-end": "url(#pj-arrow)"
				}, c), i > 0 && u(525, a - 10, 525, a - 1);
			});
			let o = f + 22 + (a.length - 1) * 56 + 23;
			if (t.rejoin) {
				let e = i(Math.min(t.rejoin, n.length) - 1) + 23;
				$("path", {
					d: `M410,${o + 8} C340,${o + 8} 330,${e} 260,${e}`,
					class: "pj-act-line dashed",
					"marker-end": "url(#pj-arrow)"
				}, c);
			}
			f += a.length * 56 + 50;
		}
	};
	var a = Ht();
	return g(() => (e) => (t = e, requestAnimationFrame(r)), a), a;
}
d(["click", "keydown"]);
// src/ProjectApp.tsx
var Xt = /* @__PURE__ */ b("<nav class=pj-tree aria-label=Products><!><div class=pj-tree-foot><a class=pj-link download>Export SRS (.md)</a><a class=pj-link target=_blank rel=noopener>Printable SRS (PDF)</a><a class=pj-link download>Requirements (.csv)</a><button type=button class=\"pj-link pj-left\"title=\"A document next to the project, to annotate and share\">Save SRS as a document"), Zt = /* @__PURE__ */ b("<p class=pj-error>"), Qt = /* @__PURE__ */ b("<section class=pj-main><header class=pj-tabs><span class=pj-sync></span></header><div class=pj-body>"), $t = /* @__PURE__ */ b("<div class=pj-app>"), en = /* @__PURE__ */ b("<p class=\"pj-muted pj-pad\">"), tn = /* @__PURE__ */ b("<div class=pj-node><button type=button class=pj-node-name><span class=pj-key></span> </button><button type=button class=pj-icon title=\"Add a sub-product\">+"), nn = /* @__PURE__ */ b("<form class=pj-add-product><div class=pj-muted>New product under </div><input name=key placeholder=KEY required pattern=[A-Za-z0-9]{1,16}><input name=name placeholder=Name><div class=pj-row><button type=submit>Add</button><button type=button>Cancel"), rn = /* @__PURE__ */ b("<button type=button>"), an = [
	["overview", "Overview"],
	["requirements", "Requirements"],
	["use-cases", "Use cases"],
	["actors", "Actors"],
	["diagram", "Diagram"],
	["matrix", "Traceability"]
];
function on(i) {
	let [l, d] = o({}), h = D(i.sdk, "projects", "project", () => i.path, (e) => d(e.issues ?? {})), [v, b] = o(""), [x, S] = o(), [C, w] = o("requirements"), [T, E] = o(), [O, k] = o(), j = () => h.data(), M, N = i.sdk.client.events((e) => {
		let t = "path" in e ? e.path : e.to;
		/\.kanban(\/|$)/.test(t) && (clearTimeout(M), M = setTimeout(() => void h.reload(), 300));
	});
	s(() => (N(), clearTimeout(M)));
	let P = () => x() ?? j()?.product.key, F = (e) => {
		b(e instanceof Error ? e.message : String(e)), setTimeout(() => b(""), 5e3);
	}, I = async (e) => {
		try {
			return await h.op(e);
		} catch (e) {
			return F(e), [];
		}
	}, L = async (e, t) => {
		try {
			let n = await i.sdk.fetch(`/p/projects/${e}?path=${encodeURIComponent(i.path)}`, {
				method: "POST",
				headers: { "content-type": "application/json" },
				body: JSON.stringify(t)
			}), r = await n.json();
			if (!n.ok) throw Error(r?.error ?? n.statusText);
			return await h.reload(), r;
		} catch (e) {
			F(e);
			return;
		}
	}, R = {
		project: j,
		issues: l,
		run: I,
		post: L,
		path: i.path,
		sdk: i.sdk,
		open: (e, t, n) => {
			S(e), w(t), E(n);
		}
	}, z = a(() => j() ? Y(j().product) : []);
	var B = $t();
	return m(B, u(n, {
		get when() {
			return j();
		},
		get fallback() {
			var e = en();
			return m(e, () => h.error() || "Loading project…"), e;
		},
		get children() {
			return [(() => {
				var t = Xt(), r = t.firstChild, a = r.nextSibling, o = a.firstChild, s = o.nextSibling, l = s.nextSibling, d = l.nextSibling, h = p();
				return m(t, u(e, {
					get each() {
						return z();
					},
					children: (e) => (() => {
						var t = tn(), n = t.firstChild, r = n.firstChild;
						r.nextSibling;
						var i = n.nextSibling;
						return n._$$click = () => {
							S(e.path), E(void 0);
						}, m(r, () => e.product.key), m(n, () => e.product.name, null), i._$$click = () => k(e.path), f(() => ({
							e: `${e.depth * 14 + 8}px`,
							t: P() === e.path
						}), ({ e, t: r }, i) => {
							e !== i?.e && y(t, "padding-left", e), r !== i?.t && n.classList.toggle("on", r);
						}), t;
					})()
				}), r), m(t, u(n, {
					get when() {
						return O();
					},
					children: (e) => (() => {
						var t = nn(), n = t.firstChild;
						n.firstChild;
						var r = n.nextSibling, i = r.nextSibling.nextSibling.firstChild.nextSibling;
						return t.addEventListener("submit", async (t) => {
							t.preventDefault();
							let n = new FormData(t.currentTarget), r = await I({
								op: "add_product",
								parent: e(),
								key: String(n.get("key")),
								name: String(n.get("name"))
							});
							k(void 0), r[0]?.code && S(r[0].code);
						}), m(n, e, null), g(() => (e) => requestAnimationFrame(() => e.focus()), r), i._$$click = () => k(void 0), t;
					})()
				}), a), d._$$click = async () => {
					let e = await L("snapshot", {});
					e?.path && A(i.sdk, e.path);
				}, f(() => ({
					e: `/p/projects/export?path=${encodeURIComponent(i.path)}&format=md`,
					t: `/p/projects/export?path=${encodeURIComponent(i.path)}&format=html`,
					a: `/p/projects/export?path=${encodeURIComponent(i.path)}&format=csv`
				}), ({ e, t, a: n }, r) => {
					e !== r?.e && _(o, "href", e), t !== r?.t && _(s, "href", t), n !== r?.a && _(l, "href", n), c(o, h), c(s, h), c(l, h);
				}), t;
			})(), (() => {
				var i = Qt(), a = i.firstChild, o = a.firstChild, s = a.nextSibling;
				return m(a, u(e, {
					each: an,
					children: ([e, t]) => (() => {
						var n = rn();
						return n._$$click = () => (w(e), E(void 0)), m(n, t), f(() => C() === e, (e) => {
							n.classList.toggle("on", e);
						}), n;
					})()
				}), o), m(o, () => h.saving() ? "Saving…" : ""), m(i, u(n, {
					get when() {
						return v();
					},
					get children() {
						var e = Zt();
						return m(e, v), e;
					}
				}), s), m(s, u(r, { get children() {
					return [
						u(t, {
							get when() {
								return C() === "overview";
							},
							get children() {
								return u(yt, {
									ctx: R,
									get path() {
										return P();
									}
								});
							}
						}),
						u(t, {
							get when() {
								return C() === "requirements";
							},
							get children() {
								return u(He, {
									ctx: R,
									get path() {
										return P();
									},
									get selected() {
										return T();
									},
									select: E
								});
							}
						}),
						u(t, {
							get when() {
								return C() === "use-cases";
							},
							get children() {
								return u(Ut, {
									ctx: R,
									get path() {
										return P();
									},
									get selected() {
										return T();
									},
									select: E
								});
							}
						}),
						u(t, {
							get when() {
								return C() === "actors";
							},
							get children() {
								return u(St, {
									ctx: R,
									get path() {
										return P();
									}
								});
							}
						}),
						u(t, {
							get when() {
								return C() === "diagram";
							},
							get children() {
								return u(wt, {
									ctx: R,
									get path() {
										return P();
									}
								});
							}
						}),
						u(t, {
							get when() {
								return C() === "matrix";
							},
							get children() {
								return u(Tt, {
									ctx: R,
									get path() {
										return P();
									}
								});
							}
						})
					];
				} })), f(() => !!h.saving(), (e) => {
					o.classList.toggle("saving", e);
				}), i;
			})()];
		}
	})), B;
}
d(["click"]), O("stilla-projects-css", ".pj-app{height:100%;min-height:0;display:flex}.pj-pad{padding:24px}.pj-muted{color:var(--fg-muted);font-size:13px}.pj-small{font-size:12px}.pj-grow{flex:1}.pj-row{flex-wrap:wrap;align-items:center;gap:6px;margin-top:10px;display:flex}.pj-gap{margin-top:24px}.pj-link{color:var(--accent);cursor:pointer;background:0 0;border:0;padding:0 2px;font-size:13px;text-decoration:none}.pj-icon{cursor:pointer;color:var(--fg-muted);background:0 0;border:0;border-radius:4px;padding:0 5px;font-size:13px}.pj-icon:hover:not(:disabled){background:var(--bg-active);color:var(--fg)}.pj-icon:disabled{opacity:.3}.pj-primary{border:1px solid var(--accent);background:var(--accent);color:var(--accent-fg);border-radius:var(--radius-sm);cursor:pointer;padding:4px 12px;font-size:13px}.pj-primary:disabled{opacity:.45;cursor:default}.pj-danger{border:1px solid var(--border);background:var(--bg);color:var(--danger);border-radius:var(--radius-sm);cursor:pointer;padding:3px 10px;font-size:13px}.pj-error{color:var(--danger);margin:0;padding:6px 16px;font-size:13px}.pj-ok{color:var(--ok);font-size:12px;font-weight:600}.pj-app input:not([type=checkbox]),.pj-app select,.pj-app textarea{border:1px solid var(--border);border-radius:var(--radius-sm);background:var(--bg);padding:3px 7px;font-size:13px}.pj-app textarea{resize:vertical;width:100%}.pj-app .pj-inline{background:0 0;border-color:#0000;width:100%}.pj-app .pj-inline:hover,.pj-app .pj-inline:focus{border-color:var(--border);background:var(--bg)}.pj-app form button,.pj-confirm button,.pj-add-product button{border:1px solid var(--border);background:var(--bg);border-radius:var(--radius-sm);cursor:pointer;padding:3px 10px;font-size:13px}.pj-tree{border-right:1px solid var(--border);background:var(--bg-sidebar);flex-direction:column;flex:none;width:230px;padding:10px 6px;display:flex;overflow-y:auto}.pj-node{align-items:center;display:flex}.pj-node-name{text-align:left;border-radius:var(--radius-sm);cursor:pointer;white-space:nowrap;text-overflow:ellipsis;background:0 0;border:0;flex:1;padding:5px 6px;font-size:13px;overflow:hidden}.pj-node-name:hover{background:var(--bg-hover)}.pj-node-name.on{background:var(--bg-active);font-weight:600}.pj-node .pj-icon{opacity:0}.pj-node:hover .pj-icon{opacity:1}.pj-key{font-family:var(--mono);color:var(--fg-muted);font-size:11px}.pj-add-product{background:var(--bg);border:1px solid var(--border);border-radius:var(--radius);flex-direction:column;gap:4px;margin:6px 0;padding:8px;display:flex}.pj-tree-foot{border-top:1px solid var(--border);flex-direction:column;gap:4px;margin-top:auto;padding:10px 6px 4px;display:flex}.pj-main{flex-direction:column;flex:1;min-width:0;display:flex}.pj-tabs{border-bottom:1px solid var(--border);align-items:flex-end;gap:2px;padding:8px 14px 0;display:flex}.pj-tabs button{cursor:pointer;color:var(--fg-muted);background:0 0;border:0;border-bottom:2px solid #0000;margin-bottom:-1px;padding:7px 12px;font-size:13px}.pj-tabs button.on{color:var(--fg);border-bottom-color:var(--accent);font-weight:600}.pj-sync{color:var(--accent);margin-left:auto;padding-bottom:8px;font-size:12px}.pj-body{flex:1;min-height:0;overflow:auto}.pj-split{height:100%;min-height:0;display:flex}.pj-list{flex:1;min-width:0;padding:12px 16px;overflow:auto}.pj-filters{flex-wrap:wrap;align-items:center;gap:6px;margin-bottom:10px;display:flex}.pj-confirm{background:var(--bg-selected);border-radius:var(--radius-sm);flex-wrap:wrap;align-items:center;gap:6px;margin-bottom:8px;padding:6px 10px;font-size:13px;display:flex}.pj-table{border-collapse:collapse;width:100%;font-size:13px}.pj-table th{text-align:left;color:var(--fg-muted);border-bottom:1px solid var(--border);white-space:nowrap;padding:5px 6px;font-weight:600}.pj-table td{border-bottom:1px solid var(--border);vertical-align:middle;padding:3px 6px}.pj-req-row{cursor:pointer}.pj-req-row:hover{background:var(--bg-hover)}.pj-req-row.on{background:var(--bg-selected)}.pj-req-row.over{box-shadow:inset 0 0 0 2px var(--accent)}tr.uncovered td:first-child{box-shadow:inset 3px 0 #d9730d}.pj-matrix tr.uncovered{background:#d9730d12}.pj-code{font-family:var(--mono);white-space:nowrap;font-size:12px}.pj-twisty{cursor:pointer;width:16px;color:var(--fg-muted);background:0 0;border:0;padding:0;display:inline-block}.pj-app select.pj-badge,.pj-app select.pj-type{border-color:#0000;border-radius:10px;padding:1px 6px;font-size:12px}.pr-mandatory{color:#5d1715;background:#ffe2dd}.pr-desirable{color:#402c1b;background:#fdecc8}.pr-optional,.st-draft{color:#32302c;background:#e3e2e0}.st-review{color:#412454;background:#e8deee}.st-approved{color:#183347;background:#d3e5ef}.st-implemented{color:#1c3829;background:#dbeddb}.st-verified{color:#fff;background:#448361}.st-rejected{color:#5d1715;background:#ffe2dd;text-decoration:line-through}.pj-app select.pj-type{background:var(--bg-active)}.pj-badge-s{border-radius:4px;margin-left:6px;padding:0 4px;font-size:10px;font-weight:700}.pj-suggest{border:1px dashed var(--ok);color:var(--ok);cursor:pointer;background:0 0;border-radius:10px;margin-left:4px;padding:0 6px;font-size:11px}.pj-uc-chip{border:1px solid var(--border);background:var(--bg);cursor:pointer;border-radius:10px;margin:1px 2px;padding:0 7px;font-size:11.5px}.pj-issue{border:1px solid var(--border);background:var(--bg);cursor:pointer;font-size:11.5px;font-family:var(--mono);border-radius:10px;align-items:center;gap:5px;margin:1px 2px;padding:0 7px;display:inline-flex}.pj-issue-col{font-family:var(--font);color:var(--fg-muted)}.pj-issue.done{border-color:var(--ok);color:var(--ok)}.pj-issue.done .pj-issue-col{color:var(--ok)}.pj-issue.archived{opacity:.5}.pj-issue-row{align-items:center;gap:6px;margin-bottom:6px;font-size:13px;display:flex}.pj-drop-top{border:1px dashed var(--border);border-radius:var(--radius);text-align:center;color:var(--fg-muted);margin-top:8px;padding:10px;font-size:13px}.pj-drop-top.over{border-color:var(--accent);color:var(--accent)}.pj-detail{border-left:1px solid var(--border);flex:none;width:min(460px,45%);padding:12px 20px 40px;overflow-y:auto}.pj-detail-head,.pj-uc-head{align-items:center;gap:6px;display:flex}.pj-detail-title{field-sizing:content;margin:8px 0;font-weight:700;resize:none!important;border:0!important;padding:2px 0!important;font-size:20px!important}.pj-props{grid-template-columns:110px 1fr;align-items:center;gap:8px 12px;font-size:13px;display:grid}.pj-props>label{color:var(--fg-muted)}.pj-props>input,.pj-props>select{justify-self:stretch}.pj-section{margin-top:20px}.pj-section h4{color:var(--fg-muted);text-transform:uppercase;letter-spacing:.03em;align-items:center;gap:8px;margin:0 0 8px;font-size:12px;display:flex}.pj-md{font-size:14px;line-height:1.55}.pj-area{font-size:14px!important}.pj-list-item{align-items:center;gap:6px;margin-bottom:3px;display:flex}.pj-list-item input{flex:1}.pj-bullet{color:var(--fg-faint)}.pj-app .pj-list-add{border-style:dashed;width:100%}.pj-chips{flex-wrap:wrap;gap:4px;display:flex}.pj-chip{border:1px solid var(--border);background:var(--bg);cursor:pointer;opacity:.6;border-radius:12px;padding:1px 9px;font-size:12px}.pj-chip.on{opacity:1;border-color:var(--accent);background:var(--bg-selected)}.pj-uc-list{border-right:1px solid var(--border);flex-direction:column;flex:none;gap:4px;width:260px;padding:12px;display:flex;overflow-y:auto}.pj-uc-item{text-align:left;border-radius:var(--radius-sm);cursor:pointer;background:0 0;border:0;flex-wrap:wrap;gap:4px;padding:6px 8px;font-size:13px;display:flex}.pj-uc-item:hover{background:var(--bg-hover)}.pj-uc-item.on{background:var(--bg-selected)}.pj-uc-meta{width:100%;color:var(--fg-muted);font-size:11px}.pj-uc-editor{flex:1;min-width:0;padding:14px 22px 60px;overflow-y:auto}.pj-app .pj-uc-title{border-color:#0000;width:100%;margin:6px 0 12px;padding:2px 0;font-size:22px;font-weight:700}.pj-steps{margin:0;padding:0;list-style:none}.pj-step{align-items:center;gap:6px;margin-bottom:4px;display:flex}.pj-step input{flex:1}.pj-step select{width:140px}.pj-step-n{text-align:right;width:22px;color:var(--fg-muted);font-variant-numeric:tabular-nums;font-size:13px}.pj-step-add input{border-style:dashed!important}.pj-branch{border-left:3px solid var(--border);margin-bottom:10px;padding:4px 0 4px 10px}.pj-branch-head{flex-wrap:wrap;align-items:center;gap:6px;margin-bottom:4px;font-size:13px;display:flex}.pj-activity-host{color:var(--fg-muted);font-size:13px;overflow-x:auto}.pj-activity{width:100%;font:12px var(--font)}.pj-act-box{fill:var(--bg);stroke:var(--fg);stroke-width:1.2px}.pj-act-box.alt{stroke:#2f6fe4}.pj-act-box.ext{stroke:#d9730d}.pj-act-who{fill:var(--fg-muted);text-transform:uppercase;letter-spacing:.04em;font-size:10.5px}.pj-act-what{fill:var(--fg)}.pj-act-line{stroke:var(--fg-muted);stroke-width:1.3px;fill:none}.pj-act-line.dashed{stroke-dasharray:5 4}.pj-act-head{fill:var(--fg-muted)}.pj-act-start{fill:var(--fg)}.pj-act-end-ring{fill:none;stroke:var(--fg);stroke-width:1.5px}.pj-act-cond{fill:var(--fg-muted);font-style:italic}.pj-overview,.pj-actors,.pj-diagram,.pj-matrix-wrap{max-width:1100px;padding:16px 22px 40px}.pj-overview .pj-props{max-width:640px}.pj-key-input{font-family:var(--mono);text-transform:uppercase;width:140px}.pj-stats{flex-wrap:wrap;gap:12px;margin:18px 0;display:flex}.pj-stat{border:1px solid var(--border);border-radius:var(--radius);flex-direction:column;gap:2px;min-width:150px;padding:10px 14px;display:flex}.pj-stat b{font-size:22px}.pj-stat span{color:var(--fg-muted);font-size:12px}.pj-bar{background:var(--bg-active);border-radius:2px;height:4px;margin-top:4px;overflow:hidden}.pj-bar div{background:var(--ok);height:100%}.pj-warn{border-radius:var(--radius-sm);background:#d9730d1a;padding:8px 12px;font-size:13px}.pj-inherited td{color:var(--fg-muted)}.pj-matrix th.pj-matrix-uc{text-align:center}.pj-cell{text-align:center;padding:0!important}.pj-cell-btn{cursor:pointer;width:100%;min-width:34px;height:28px;color:var(--ok);background:0 0;border:0;font-weight:700}.pj-cell-btn:hover{background:var(--bg-hover)}.pj-cell-btn.on{background:#4483611f}.pj-source pre{background:var(--bg-sidebar);border-radius:var(--radius-sm);padding:10px;font-size:12px}.diagram-usecase{padding:8px 0}.uml-svg{width:100%;font:12.5px var(--font)}.uml-system{fill:var(--bg-sidebar);stroke:var(--fg-muted);stroke-width:1.2px}.uml-system-title{fill:var(--fg);font-weight:600}.uml-case{fill:var(--bg);stroke:var(--fg);stroke-width:1.4px}.uml-label{fill:var(--fg)}.uml-actor circle,.uml-actor line{fill:var(--bg);stroke:var(--fg);stroke-width:1.8px;stroke-linecap:round}.uml-assoc{stroke:var(--fg);stroke-width:1.3px}.uml-dep{stroke:var(--fg-muted);stroke-width:1.3px;stroke-dasharray:6 4}.uml-stereo{fill:var(--fg-muted);paint-order:stroke;stroke:var(--bg-sidebar);stroke-width:4px;font-size:11px}.uml-arrow-open{fill:none;stroke:var(--fg-muted);stroke-width:1.3px}.uml-arrow-tri{fill:var(--bg);stroke:var(--fg);stroke-width:1.3px}.pj-reqs td:nth-child(2){width:100%;min-width:220px}.pj-reqs td:nth-child(n+3){white-space:nowrap}.pj-reqs td:nth-child(6),.pj-reqs td:nth-child(7){white-space:normal;min-width:90px}.pj-req-row.over-before td{box-shadow:inset 0 2px 0 var(--accent)}.pj-req-row.over-after td{box-shadow:inset 0 -2px 0 var(--accent)}.pj-check{align-items:center;gap:8px;margin-bottom:8px;font-size:13px;display:flex}.pj-sync-settings{max-width:640px}.pj-app input.pj-wide{width:100%}.pj-attached{margin-top:8px}.pj-attached img{border:1px solid var(--border);border-radius:var(--radius-sm);max-width:100%;margin-bottom:6px;display:block}.pj-req-row td.pj-code{cursor:grab}.pj-left{text-align:left}.pj-history{margin:0;padding:0;font-size:13px;list-style:none}.pj-history li{border-bottom:1px solid var(--border);padding:5px 0}.pj-hist-op{text-transform:uppercase;margin-right:6px;font-size:11px;font-weight:700}.pj-hist-op.added,.pj-change.added .pj-hist-op{color:var(--ok)}.pj-hist-op.removed,.pj-change.removed .pj-hist-op{color:var(--danger)}.pj-hist-op.changed,.pj-change.changed .pj-hist-op{color:#d9730d}.pj-hist-detail{color:var(--fg-muted);padding-left:12px;font-size:12.5px}.pj-baselines{max-width:760px}.pj-baseline{align-items:baseline;gap:10px;padding:4px 0;font-size:13px;display:flex}.pj-changes{border:1px solid var(--border);border-radius:var(--radius);flex-direction:column;gap:6px;margin-top:10px;padding:10px 12px;font-size:13px;display:flex}"), document.getElementById("stilla-docs-css") || O("stilla-docs-diagrams-css", ".docs-app,.text-app{flex-direction:column;height:100%;min-height:0;display:flex}.docs-toolbar{z-index:4;background:var(--bg);border-bottom:1px solid var(--border);flex-wrap:wrap;align-items:center;gap:2px;padding:6px 16px;display:flex;position:sticky;top:0}.tb{min-width:30px;height:28px;color:var(--fg-muted);font:600 13px var(--font);cursor:pointer;background:0 0;border:0;border-radius:6px;padding:0 7px}.tb:hover{background:var(--bg-hover);color:var(--fg)}.tb.on{background:var(--bg-active);color:var(--fg)}.tb-sep{background:var(--border);width:1px;height:18px;margin:0 6px}.tb-right{align-items:center;gap:8px;margin-left:auto;display:flex}.peers{display:flex}.peer{border:2px solid var(--bg);color:#fff;width:24px;height:24px;font:600 11px var(--font);border-radius:50%;place-items:center;margin-left:-6px;display:grid}.sync{color:var(--fg-muted);align-items:center;gap:6px;font-size:12px;display:inline-flex}.sync:before{content:\"\";background:var(--fg-faint);border-radius:50%;width:7px;height:7px}.sync.connected:before{background:var(--ok)}.sync.disconnected:before{background:var(--danger)}.export{position:relative}.export-menu{z-index:20;background:var(--bg);border:1px solid var(--border);border-radius:var(--radius);min-width:180px;box-shadow:var(--shadow);padding:4px;position:absolute;top:calc(100% + 4px);right:0}.export-menu button{text-align:left;cursor:pointer;background:0 0;border:0;border-radius:6px;width:100%;padding:6px 10px;display:block}.export-menu button:hover{background:var(--bg-hover)}.docs-main{flex:1;min-height:0;display:flex}.docs-scroll{flex:1;overflow:auto}.outline{border-right:1px solid var(--border);flex:none;width:220px;padding:16px 8px;overflow:auto}.outline-title{color:var(--fg-muted);text-transform:uppercase;letter-spacing:.04em;padding:0 8px 8px;font-size:12px;font-weight:600}.outline-item{width:100%;color:var(--fg-muted);text-align:left;cursor:pointer;text-overflow:ellipsis;white-space:nowrap;background:0 0;border:0;border-radius:6px;padding:4px 8px;display:block;overflow:hidden}.outline-item:hover{background:var(--bg-hover);color:var(--fg)}.docs-loading,.docs-error{text-align:center;color:var(--fg-muted);padding:48px}.docs-error{color:var(--danger)}.doc-page{max-width:760px;margin:0 auto;padding:56px 64px 32px}.doc-body{min-height:50vh;color:var(--fg);caret-color:var(--fg);outline:none;font:16px/1.62 ui-sans-serif,-apple-system,BlinkMacSystemFont,Segoe UI,Helvetica,Apple Color Emoji,Arial,sans-serif}.doc-body>*{margin:2px 0;padding:3px 2px}.doc-body>*+*{margin-top:2px}.doc-body h1{letter-spacing:-.01em;margin:1.1em 0 .1em;font-size:1.875em;font-weight:700;line-height:1.3}.doc-body>h1:first-child{margin:0 0 .35em;font-size:2.5em;line-height:1.2}.doc-body h2{margin:1em 0 .05em;font-size:1.5em;font-weight:650;line-height:1.3}.doc-body h3{margin:.8em 0 .05em;font-size:1.25em;font-weight:600;line-height:1.3}.doc-body h4,.doc-body h5,.doc-body h6{margin:.6em 0 0;font-size:1em;font-weight:600}.doc-body ::selection{background:color-mix(in srgb, var(--accent) 28%, transparent)}.doc-body mark{color:inherit;background:#fbf3a6;border-radius:3px;padding:0 2px}@media (prefers-color-scheme:dark){.doc-body mark{background:#6b5d12}}.doc-body u{text-underline-offset:3px;text-decoration-thickness:1px}.doc-body p{margin:0}.doc-body a{color:var(--accent);text-underline-offset:2px;cursor:pointer;text-decoration:underline}.doc-body a[href^=\"stilla://\"]{background:color-mix(in srgb, var(--accent) 10%, transparent);border-radius:4px;padding:0 2px;text-decoration:none}.doc-body a[href^=\"stilla://\"]:before{content:\"↗ \";font-size:.85em}.doc-body code{font:.88em var(--mono);background:var(--bg-hover);border-radius:4px;padding:1px 5px}.doc-body pre{border-radius:var(--radius);background:var(--bg-sidebar);border:1px solid var(--border);padding:14px 16px;overflow-x:auto}.doc-body pre code{background:0 0;padding:0;font-size:13.5px}.doc-body blockquote{border-left:3px solid var(--border);color:var(--fg-muted);margin:0;padding:2px 16px}.doc-body ul,.doc-body ol{margin:0;padding-left:26px}.doc-body li>p{margin:0}.doc-body ul[data-type=taskList]{padding-left:4px;list-style:none}.doc-body ul[data-type=taskList] li{align-items:flex-start;gap:8px;display:flex}.doc-body ul[data-type=taskList] li>label{margin-top:.3em}.doc-body ul[data-type=taskList] li[data-checked=true]>div{color:var(--fg-muted);text-decoration:line-through}.doc-body hr{border:0;border-top:1px solid var(--border);margin:1.6em 0}.doc-body img{border-radius:var(--radius);vertical-align:middle;max-width:100%}.doc-body img.ProseMirror-selectednode{outline:2px solid var(--accent)}.doc-body table{border-collapse:collapse;table-layout:fixed;width:100%;margin:1em 0}.doc-body th,.doc-body td{border:1px solid var(--border);vertical-align:top;padding:6px 10px;position:relative}.doc-body th{background:var(--bg-sidebar);text-align:left;font-weight:600}.doc-body .selectedCell:after{content:\"\";background:color-mix(in srgb, var(--accent) 14%, transparent);pointer-events:none;position:absolute;inset:0}.doc-body .raw-block{color:var(--fg-muted);border-style:dashed;font-size:13px}.doc-body .raw-inline{color:var(--fg-muted)}.doc-body .is-empty:before,.doc-body p.is-editor-empty:first-child:before{content:attr(data-placeholder);float:left;pointer-events:none;height:0;color:var(--fg-faint)}.doc-body>h1:first-child.is-empty:before{color:color-mix(in srgb, var(--fg-faint) 70%, transparent)}.collaboration-carets__caret{word-break:normal;pointer-events:none;border-left:1px solid;border-right:1px solid;margin:0 -1px;position:relative}.collaboration-carets__label{color:#fff;font:600 11px/1.3 var(--font);white-space:nowrap;-webkit-user-select:none;user-select:none;border-radius:4px 4px 4px 0;padding:1px 5px;position:absolute;top:-1.4em;left:-1px}.collaboration-carets__selection{mix-blend-mode:multiply}.doc-foot{max-width:780px;color:var(--fg-faint);border-top:1px solid var(--border);margin:0 auto;padding:16px 48px 96px;font-size:12px}.backlinks{color:var(--fg-muted);margin-top:14px;font-size:13px}.backlinks-title{margin-bottom:6px;font-weight:600}.backlinks a{color:var(--accent);padding:3px 0;text-decoration:none;display:block}.suggest{z-index:70;background:var(--bg);border:1px solid var(--border);width:290px;max-height:300px;box-shadow:var(--shadow);border-radius:10px;padding:4px;position:fixed;overflow-y:auto}.suggest-item{width:100%;color:var(--fg);text-align:left;cursor:pointer;background:0 0;border:0;border-radius:6px;align-items:center;gap:10px;padding:6px 8px;display:flex}.suggest-item.active{background:var(--bg-selected)}.suggest-icon{border:1px solid var(--border);background:var(--bg);width:28px;height:28px;font:600 12px var(--font);color:var(--fg-muted);border-radius:6px;flex:none;place-items:center;display:grid}.suggest-text{flex-direction:column;min-width:0;display:flex}.suggest-hint{color:var(--fg-muted);text-overflow:ellipsis;white-space:nowrap;font-size:12px;overflow:hidden}.suggest-empty{color:var(--fg-muted);padding:10px;font-size:13px}.text-host{flex:1;min-height:0;overflow:auto}.text-host .cm-editor{height:100%;font:14px/1.6 var(--mono)}.text-host .cm-editor.cm-focused{outline:none}.text-host .cm-gutters{background:var(--bg);border-right:1px solid var(--border);color:var(--fg-faint)}.text-host .cm-content{caret-color:var(--fg)}.text-host .cm-ySelectionInfo{font:600 11px var(--font);color:#fff;padding:1px 4px}.text-app.nowrap .cm-lineWrapping{white-space:pre}@media print{.sidebar,.toolbar,.docs-toolbar,.outline,.doc-foot,.inspector{display:none!important}.layout{display:block!important}.doc-page{max-width:none;padding:0}.content,.docs-scroll,.viewer-body{height:auto!important;overflow:visible!important}}.tb-hint{color:var(--fg-faint);margin-left:10px;font-size:12px}.tb-hint kbd{border:1px solid var(--border);font:11px var(--mono);border-radius:4px;padding:0 4px}.callout{background:color-mix(in srgb, var(--fg) 4%, var(--bg));border-radius:6px;gap:10px;display:flex;margin:6px 0!important;padding:14px 16px 14px 12px!important}.callout[data-kind=tip]{background:color-mix(in srgb, var(--ok) 10%, var(--bg))}.callout[data-kind=important]{background:color-mix(in srgb, #8a5cf6 10%, var(--bg))}.callout[data-kind=warning]{background:color-mix(in srgb, #e8a400 13%, var(--bg))}.callout[data-kind=caution]{background:color-mix(in srgb, var(--danger) 10%, var(--bg))}.callout-icon{cursor:pointer;background:0 0;border:0;border-radius:4px;flex:none;width:24px;height:24px;padding:0;font-size:18px;line-height:24px}.callout-icon:hover{background:var(--bg-hover)}.callout-content{flex:1;min-width:0}.callout-content>*{margin:0}.callout-content>*+*{margin-top:6px}.doc-body .toggle{gap:4px;display:flex}.doc-body .toggle>button{width:22px;height:22px;color:var(--fg-muted);cursor:pointer;transition:transform var(--speed);background:0 0;border:0;border-radius:4px;flex:none;margin-top:3px;padding:0}.doc-body .toggle>button:before{content:\"▸\";font-size:14px}.doc-body .toggle.is-open>button{transform:rotate(90deg)}.doc-body .toggle>button:hover{background:var(--bg-hover)}.doc-body .toggle>div{flex:1;min-width:0}.doc-body .toggle summary{font-weight:500;list-style:none}.doc-body .toggle summary::-webkit-details-marker{display:none}.doc-body .toggle [data-type=detailsContent]{padding-left:2px}.doc-body .toggle:not(.is-open) [data-type=detailsContent]{display:none}.nbar{z-index:60;background:var(--bg);border:1px solid var(--border);box-shadow:var(--shadow);border-radius:8px;flex-direction:column;padding:3px;display:flex}.nb-row{align-items:center;gap:1px;display:flex}.nb{min-width:28px;height:28px;color:var(--fg);font:600 13px var(--font);cursor:pointer;white-space:nowrap;background:0 0;border:0;border-radius:5px;padding:0 7px}.nb:hover{background:var(--bg-hover)}.nb.on{color:var(--accent);background:color-mix(in srgb, var(--accent) 10%, transparent)}.nb.danger{color:var(--danger)}.nb-wide{color:var(--fg-muted);font-weight:500}.nb-sep{background:var(--border);width:1px;height:18px;margin:0 3px}.nb-linkrow{padding:4px 2px 2px}.nb-input,.nb-select{border:1px solid var(--border);background:var(--bg);width:100%;height:28px;color:var(--fg);font:13px var(--font);border-radius:5px;outline:none;padding:0 8px}.nb-input:focus{border-color:var(--accent)}.table-bar,.code-bar{flex-direction:row;align-items:center;gap:1px}.code-bar .nb-select{width:auto;height:24px;color:var(--fg-muted);background:0 0;border:0}.code-bar .nb{height:24px;color:var(--fg-muted);font-weight:500}.nmenu{z-index:80;background:var(--bg);border:1px solid var(--border);width:220px;max-height:60vh;box-shadow:var(--shadow);animation:ui-pop var(--speed) ease-out;border-radius:8px;padding:4px;position:fixed;overflow-y:auto}.nmenu-title{color:var(--fg-faint);text-transform:uppercase;letter-spacing:.04em;padding:6px 8px 4px;font-size:11px;font-weight:600}.nmenu-item{width:100%;height:30px;color:var(--fg);font:14px var(--font);text-align:left;cursor:pointer;background:0 0;border:0;border-radius:5px;align-items:center;gap:10px;padding:0 8px;display:flex}.nmenu-item:hover{background:var(--bg-hover)}.nmenu-item.on{color:var(--accent)}.nmenu-item.danger{color:var(--danger)}.nmenu-icon{text-align:center;width:22px;font:600 12px var(--font);color:var(--fg-muted)}.nmenu-sep{background:var(--border);height:1px;margin:4px 6px}.block-handle{transition:opacity var(--speed);gap:0;padding-right:4px;display:flex}.bh-btn{width:22px;height:24px;color:var(--fg-faint);font:14px/24px var(--font);cursor:pointer;background:0 0;border:0;border-radius:4px;padding:0}.bh-btn:hover{background:var(--bg-hover);color:var(--fg-muted)}.bh-grip{cursor:grab;letter-spacing:-3px;text-align:center;-webkit-user-select:none;user-select:none;font-size:13px}.ProseMirror-selectednode:not(img){background:color-mix(in srgb, var(--accent) 9%, transparent);border-radius:4px;outline:none}.ProseMirror-gapcursor:after{border-top-color:var(--fg)}.doc-body pre{position:relative}.doc-body .diagram-preview{border:1px solid var(--border);border-radius:var(--radius);background:var(--bg);cursor:pointer;margin:4px 0 12px;padding:12px;position:relative;overflow-x:auto}.doc-body .diagram-preview:hover{border-color:color-mix(in srgb, var(--accent) 45%, var(--border))}.doc-body .diagram-preview svg{max-width:100%;height:auto;margin:0 auto;display:block}.doc-body .diagram-mermaid{background:var(--bg-sidebar)}.doc-body pre.diagram-folded{display:none}.doc-body pre.diagram-source:not(.diagram-folded){border-bottom-right-radius:0;border-bottom-left-radius:0;margin-bottom:0}.doc-body pre.diagram-source:not(.diagram-folded)+.diagram-preview{border-top-left-radius:0;border-top-right-radius:0;margin-top:0}.diagram-error{font:12.5px var(--mono);color:#c92a2a;white-space:pre-wrap}.plot-svg{width:100%;font:11px var(--font);-webkit-user-select:none;user-select:none;touch-action:none}.diagram-plot .plot-svg{cursor:grab}.diagram-plot .plot-svg:active{cursor:grabbing}.plot-title{fill:var(--fg);font-size:14px;font-weight:600}.plot-tick{fill:var(--fg-muted)}.plot-grid line{stroke:var(--border);stroke-width:1px}.plot-axis line{stroke:var(--fg-muted);stroke-width:1.4px}.plot-frame{fill:none;stroke:var(--border)}.plot-curve{fill:none;stroke-width:2.4px;stroke-linejoin:round;stroke-linecap:round}.plot-point{fill:var(--fg);stroke:var(--bg);stroke-width:2px}.plot-cross{stroke:var(--fg-muted);stroke-dasharray:3 3}.plot-dot{stroke:var(--bg);stroke-width:2px}.plot-readout{font:600 11.5px var(--mono);paint-order:stroke;stroke:var(--bg);stroke-width:4px}.plot-foot{cursor:default;flex-wrap:wrap;align-items:center;gap:6px 16px;margin-top:8px;font-size:12.5px;display:flex}.plot-legend{font-family:var(--mono);color:var(--fg);align-items:center;gap:6px;display:inline-flex}.plot-legend:before{content:\"\";background:var(--c);border-radius:2px;width:14px;height:3px}.plot-param{font-family:var(--mono);align-items:center;gap:8px;display:inline-flex}.plot-param input{width:140px;accent-color:var(--accent)}.plot-param output{min-width:40px;color:var(--fg-muted)}.chart-area{opacity:.18}.chart-mark{transition:opacity .12s}.chart-svg:hover .chart-mark{opacity:.55}.chart-svg .chart-mark:hover{opacity:1}.chart-slice,.chart-point{stroke:var(--bg);stroke-width:2px}.chart-legend-text{fill:var(--fg)}.chart-tip{z-index:5;pointer-events:none;background:var(--fg);color:var(--bg);white-space:nowrap;border-radius:6px;padding:6px 9px;font-size:12px;line-height:1.4;display:none;position:absolute}.uml-svg{width:100%;font:12.5px var(--font)}.uml-system{fill:var(--bg-sidebar);stroke:var(--fg-muted);stroke-width:1.2px}.uml-system-title{fill:var(--fg);font-weight:600}.uml-case{fill:var(--bg);stroke:var(--fg);stroke-width:1.4px}.uml-label{fill:var(--fg)}.uml-actor circle,.uml-actor line{fill:var(--bg);stroke:var(--fg);stroke-width:1.8px;stroke-linecap:round}.uml-assoc{stroke:var(--fg);stroke-width:1.3px}.uml-dep{stroke:var(--fg-muted);stroke-width:1.3px;stroke-dasharray:6 4}.uml-stereo{fill:var(--fg-muted);paint-order:stroke;stroke:var(--bg-sidebar);stroke-width:4px;font-size:11px}.uml-arrow-open{fill:none;stroke:var(--fg-muted);stroke-width:1.3px}.uml-arrow-tri{fill:var(--bg);stroke:var(--fg);stroke-width:1.3px}.doc-body ul[data-type=taskList] li>label{flex:none;margin-top:.28em;display:flex}.doc-body ul[data-type=taskList] input[type=checkbox]{appearance:none;border:1.5px solid var(--fg-muted);background:var(--bg);cursor:pointer;width:16px;height:16px;transition:background var(--speed);border-radius:3px;place-items:center;margin:0;display:grid}.doc-body ul[data-type=taskList] input[type=checkbox]:checked{background:var(--accent);border-color:var(--accent)}.doc-body ul[data-type=taskList] input[type=checkbox]:checked:after{content:\"\";border:2px solid #fff;border-width:0 2px 2px 0;width:4px;height:8px;margin-top:-2px;transform:rotate(45deg)}.doc-frame{position:relative}.doc-chrome{max-width:760px;margin:0 auto;padding:24px 64px 0}.doc-chrome.hidden,.doc-page.hidden{display:none}.doc-cover{margin:0 -64px 12px;position:relative}.doc-cover img{object-fit:cover;border-radius:var(--radius);width:100%;max-height:240px;display:block}.cover-actions{opacity:0;transition:opacity var(--speed);gap:4px;display:flex;position:absolute;bottom:10px;right:10px}.doc-cover:hover .cover-actions{opacity:1}.cover-actions button{color:#fff;font:500 12px var(--font);cursor:pointer;background:#0000008c;border:0;border-radius:6px;padding:4px 9px}.doc-icon-row{align-items:center;gap:8px;min-height:32px;display:flex}.doc-icon-wrap{position:relative}.doc-icon{cursor:pointer;min-width:32px;height:32px;color:var(--fg-faint);background:0 0;border:0;border-radius:6px;place-items:center;padding:0 4px;font-size:24px;line-height:1;display:grid}.doc-icon:hover{background:var(--bg-hover)}.add-cover{color:var(--fg-faint);font:500 12px var(--font);cursor:pointer;opacity:0;transition:opacity var(--speed);background:0 0;border:0;border-radius:6px;padding:3px 8px}.doc-chrome:hover .add-cover{opacity:1}.add-cover:hover{background:var(--bg-hover);color:var(--fg-muted)}.icon-picker{z-index:30;background:var(--bg);border:1px solid var(--border);width:248px;box-shadow:var(--shadow);border-radius:10px;padding:8px;position:absolute;top:calc(100% + 6px);left:0}.icon-grid{grid-template-columns:repeat(8,1fr);gap:2px;display:grid}.icon-grid button{cursor:pointer;background:0 0;border:0;border-radius:5px;height:28px;padding:0;font-size:17px}.icon-grid button:hover{background:var(--bg-hover)}.icon-input{border:1px solid var(--border);background:var(--bg);width:100%;height:28px;color:var(--fg);font:13px var(--font);border-radius:5px;outline:none;margin-top:6px;padding:0 8px}.icon-input:focus{border-color:var(--accent)}.icon-remove{width:100%;height:26px;color:var(--fg-muted);font:12px var(--font);text-align:left;cursor:pointer;background:0 0;border:0;border-radius:5px;margin-top:4px;padding:0 8px}.icon-remove:hover{background:var(--bg-hover);color:var(--danger)}.source-pane{max-width:860px;margin:0 auto;padding:24px 24px 64px}.source-bar{border:1px solid var(--border);border-radius:var(--radius) var(--radius) 0 0;background:var(--bg-sidebar);color:var(--fg-muted);font:500 12px var(--font);text-transform:uppercase;letter-spacing:.04em;border-bottom:0;justify-content:space-between;align-items:center;gap:8px;padding:6px 8px;display:flex}.source-host{border:1px solid var(--border);border-radius:0 0 var(--radius) var(--radius);background:var(--bg);max-height:70vh;overflow:auto}.source-host .cm-editor{font:13.5px/1.6 var(--mono)}.source-host .cm-editor.cm-focused{outline:none}.source-host .cm-content{caret-color:var(--fg);padding:12px 0}.source-host .cm-gutters{background:var(--bg-sidebar);border-right:1px solid var(--border);color:var(--fg-faint)}.comments{border-left:1px solid var(--border);background:var(--bg-sidebar);flex-direction:column;flex:none;width:300px;min-height:0;display:flex}.comments-head{font:600 12px var(--font);color:var(--fg-muted);text-transform:uppercase;letter-spacing:.04em;justify-content:space-between;align-items:center;padding:10px 10px 8px;display:flex}.comments-list{flex:1;padding:0 10px;overflow-y:auto}.comments-empty{padding:12px 4px;font-size:13px}.comment{border:1px solid var(--border);background:var(--bg);border-radius:8px;margin-bottom:8px;padding:10px}.comment.resolved{opacity:.62}.comment-head{justify-content:space-between;align-items:baseline;gap:8px;display:flex}.comment-head strong{font-size:13px}.comment-time{color:var(--fg-faint);white-space:nowrap;font-size:11px}.comment-quote{border:0;border-left:2px solid var(--border);width:100%;color:var(--fg-muted);font:italic 12px/1.4 var(--font);text-align:left;cursor:pointer;text-overflow:ellipsis;white-space:nowrap;background:0 0;margin:6px 0;padding:4px 8px;display:block;overflow:hidden}.comment-quote:hover{border-left-color:var(--accent);color:var(--fg)}.comment-body{white-space:pre-wrap;word-break:break-word;margin:4px 0 0;font-size:13.5px;line-height:1.5}.comment-actions{gap:4px;margin-top:6px;display:flex}.comment-actions button{color:var(--fg-muted);font:500 12px var(--font);cursor:pointer;background:0 0;border:0;border-radius:5px;padding:2px 7px}.comment-actions button:hover{background:var(--bg-hover);color:var(--fg)}.comment-actions button.danger:hover{color:var(--danger)}.comment-new{border-top:1px solid var(--border);flex:none;padding:10px}.comment-anchor{border-left:2px solid var(--accent);color:var(--fg-muted);font:italic 12px var(--font);text-overflow:ellipsis;white-space:nowrap;margin-bottom:6px;padding:4px 8px;overflow:hidden}.comment-new textarea{border:1px solid var(--border);background:var(--bg);width:100%;min-height:68px;color:var(--fg);font:13px/1.5 var(--font);resize:vertical;border-radius:6px;outline:none;padding:8px}.comment-new textarea:focus{border-color:var(--accent)}.comment-submit{background:var(--accent);color:#fff;width:100%;height:30px;font:600 13px var(--font);cursor:pointer;border:0;border-radius:6px;margin-top:6px}.comment-submit:disabled{opacity:.5;cursor:default}.doc-body .mention{color:var(--accent);background:color-mix(in srgb, var(--accent) 12%, transparent);border-radius:4px;padding:0 3px;font-weight:500}.doc-body .date-mention{color:#a35d00;background:#fdf1dc;border-radius:4px;padding:0 3px}@media (prefers-color-scheme:dark){.doc-body .date-mention{color:#f0b45e;background:#42330f}}.doc-body .math-inline{padding:0 1px}.doc-body .math-block{border-radius:var(--radius);background:var(--bg-sidebar);border:1px solid var(--border);text-align:center;margin:10px 0;padding:12px;overflow-x:auto}.doc-body .math-inline,.doc-body .math-block{cursor:pointer}.doc-body .math-inline:hover{background:var(--bg-hover);border-radius:3px}.doc-body .math-editing,.doc-body .math-inline.ProseMirror-selectednode,.doc-body .math-block.ProseMirror-selectednode{background:color-mix(in srgb, var(--accent) 12%, transparent);border-radius:4px;outline:none}.math-panel{z-index:60;border:1px solid var(--border);background:var(--bg);border-radius:10px;padding:8px;position:absolute;box-shadow:0 10px 30px #00000024,0 1px 3px #00000014}.math-input{box-sizing:border-box;border:1px solid var(--border);background:var(--bg-sidebar);width:100%;color:var(--fg);font:13.5px/1.5 var(--mono);resize:none;border-radius:6px;outline:none;padding:6px 8px;display:block;overflow:hidden}.math-input:focus{border-color:var(--accent)}.math-panel-bar{color:var(--fg-muted);justify-content:space-between;align-items:center;margin-top:6px;font-size:11.5px;display:flex}.math-panel-bar button{background:var(--accent);color:#fff;font:600 12px var(--font);cursor:pointer;border:0;border-radius:6px;padding:4px 10px}.katex-display{margin:0!important}.doc-body .embed-media{border-radius:var(--radius);max-width:100%;margin:8px 0;display:block}.doc-body video.embed-media{background:#000}.doc-body audio.embed-media{width:100%}.doc-body .embed-media.ProseMirror-selectednode{outline:2px solid var(--accent)}.stilla-file-card,.file-card,.bookmark-card{border:1px solid var(--border);border-radius:var(--radius);background:var(--bg);color:var(--fg);cursor:pointer;align-items:center;gap:10px;margin:6px 0;padding:10px 12px;text-decoration:none;display:flex}.stilla-file-card:hover,.file-card:hover,.bookmark-card:hover{background:var(--bg-hover)}.bookmark-card{flex-direction:row;position:relative}.bookmark-card .card-edit{opacity:0;width:28px;height:28px;color:var(--fg-muted);cursor:pointer;background:0 0;border:0;border-radius:6px;flex:none;margin-left:auto;font-size:14px}.bookmark-card:hover .card-edit{opacity:1}.bookmark-card .card-edit:hover{background:var(--bg-sidebar);color:var(--fg)}.bookmark-form{border:1px solid var(--accent);border-radius:var(--radius);background:var(--bg);box-shadow:0 0 0 3px color-mix(in srgb, var(--accent) 15%, transparent);align-items:center;gap:8px;margin:6px 0;padding:8px 10px;display:flex}.bookmark-input{border:1px solid var(--border);background:var(--bg-sidebar);min-width:0;height:30px;color:var(--fg);font:13px var(--font);border-radius:6px;outline:none;flex:2;padding:0 8px}.bookmark-input:focus{border-color:var(--accent)}.bookmark-title{flex:1}.bookmark-save{background:var(--accent);color:#fff;height:30px;font:600 12.5px var(--font);cursor:pointer;border:0;border-radius:6px;flex:none;padding:0 12px}.bookmark-empty{border:1px dashed var(--border);border-radius:var(--radius);background:var(--bg-sidebar);width:100%;color:var(--fg-muted);font:13px var(--font);text-align:left;cursor:pointer;margin:6px 0;padding:12px;display:block}.bookmark-empty:hover{background:var(--bg-hover)}.card-icon{background:var(--bg-sidebar);border-radius:6px;flex:none;place-items:center;width:28px;height:28px;font-size:15px;display:grid}.card-text{flex-direction:column;min-width:0;display:flex}.card-title{text-overflow:ellipsis;white-space:nowrap;font-size:13.5px;font-weight:600;overflow:hidden}.card-hint{color:var(--fg-muted);text-overflow:ellipsis;white-space:nowrap;font-size:12px;overflow:hidden}.doc-body .columns{align-items:flex-start;gap:16px;margin:10px 0;display:flex;position:relative}.doc-body .columns-inner{flex:1;gap:16px;min-width:0;display:flex}.doc-body .column{border-radius:6px;flex:1 1 0;min-width:0;padding:2px 6px;position:relative}.doc-body .column:hover{background:color-mix(in srgb, var(--fg) 3%, transparent)}.doc-body .column-content{min-height:24px}.column-add{border:1px dashed var(--border);width:24px;height:24px;color:var(--fg-faint);font:14px/1 var(--font);cursor:pointer;opacity:0;transition:opacity var(--speed);background:0 0;border-radius:51%;flex:none;margin-top:4px;padding:0}.doc-body .columns:hover .column-add{opacity:1}.column-add:hover{color:var(--fg);border-color:var(--fg-muted)}.column-delete{background:var(--bg);width:20px;height:20px;box-shadow:var(--shadow);color:var(--fg-muted);font:14px/1 var(--font);cursor:pointer;opacity:0;transition:opacity var(--speed);border:0;border-radius:50%;padding:0;position:absolute;top:-8px;right:-6px}.doc-body .column:hover .column-delete{opacity:1}.column-delete:hover{color:var(--danger)}.embed-overlay{z-index:120;background:#00000057;place-items:start center;padding-top:12vh;display:grid;position:fixed;inset:0}.embed-picker{background:var(--bg);border:1px solid var(--border);width:min(520px,100vw - 32px);max-height:60vh;box-shadow:var(--shadow);border-radius:12px;flex-direction:column;display:flex;overflow:hidden}.embed-search{border:0;border-bottom:1px solid var(--border);width:100%;height:44px;color:var(--fg);font:14px var(--font);background:0 0;outline:none;padding:0 14px}.embed-list{padding:4px;overflow-y:auto}.embed-hit{width:100%;color:var(--fg);text-align:left;cursor:pointer;background:0 0;border:0;border-radius:8px;align-items:center;gap:10px;padding:8px;display:flex}.embed-hit:hover{background:var(--bg-hover)}");
var sn = {
	id: "projects",
	apps: { "projects.project": on }
};
export { sn as default };
