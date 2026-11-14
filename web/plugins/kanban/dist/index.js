import { For as e, Show as t, createEffect as n, createMemo as r, createSignal as i, onCleanup as a, onSettled as o } from "solid-js";
import { claimElement as s, className as c, createComponent as l, delegateEvents as u, effect as d, insert as f, memo as p, readShallow as m, ref as h, setAttribute as g, setProperty as _, setStyleProperty as v, template as y } from "@solidjs/web";
// ../../shell/src/markdown.ts
var b = (e) => e.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
function x(e) {
	let t = e.trim();
	return /^(https?:|mailto:|\/|#|\.)/i.test(t) || !/^[a-z][a-z0-9+.-]*:/i.test(t) ? t : "#";
}
var S = (e) => e;
function C(e) {
	let t = [], n = b(e).replace(/`([^`]+)`/g, (e, n) => `\u0000${t.push(n) - 1}\u0000`);
	return n = n.replace(/!\[([^\]]*)\]\(([^)\s]+)\)/g, (e, t, n) => `<img alt="${t}" src="${b(S(x(n)))}">`).replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (e, t, n) => `<a href="${x(n)}" target="_blank" rel="noopener">${t}</a>`).replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>").replace(/(^|[^*])\*([^*\s][^*]*)\*/g, "$1<em>$2</em>").replace(/~~([^~]+)~~/g, "<del>$1</del>"), n.replace(/\u0000(\d+)\u0000/g, (e, n) => `<code>${t[Number(n)]}</code>`);
}
var w = (e) => e.trim().replace(/^\||\|$/g, "").split("|").map((e) => e.trim());
function T(e, t) {
	t && (S = t);
	let n = e.replace(/\r\n?/g, "\n").split("\n"), r = [], i = 0;
	for (; i < n.length;) {
		let e = n[i];
		if (/^```(\w*)/.exec(e)) {
			let e = [];
			for (i++; i < n.length && !n[i].startsWith("```");) e.push(n[i++]);
			i++, r.push(`<pre><code>${b(e.join("\n"))}</code></pre>`);
			continue;
		}
		let t = /^(#{1,6})\s+(.*)$/.exec(e);
		if (t) {
			r.push(`<h${t[1].length}>${C(t[2])}</h${t[1].length}>`), i++;
			continue;
		}
		if (/^(-{3,}|\*{3,})\s*$/.test(e)) {
			r.push("<hr>"), i++;
			continue;
		}
		if (e.includes("|") && /^\s*\|?\s*:?-{3,}/.test(n[i + 1] ?? "")) {
			let t = w(e);
			i += 2;
			let a = [];
			for (; i < n.length && n[i].includes("|");) a.push(w(n[i++]));
			r.push(`<table><thead><tr>${t.map((e) => `<th>${C(e)}</th>`).join("")}</tr></thead><tbody>` + a.map((e) => `<tr>${e.map((e) => `<td>${C(e)}</td>`).join("")}</tr>`).join("") + "</tbody></table>");
			continue;
		}
		if (/^>\s?/.test(e)) {
			let e = [];
			for (; i < n.length && /^>\s?/.test(n[i]);) e.push(n[i++].replace(/^>\s?/, ""));
			r.push(`<blockquote>${T(e.join("\n"))}</blockquote>`);
			continue;
		}
		let a = /^(\s*)([-*+]|\d+\.)\s+(.*)$/;
		if (a.test(e)) {
			let t = /\d/.test(a.exec(e)[2]), o = [];
			for (; i < n.length && a.test(n[i]);) {
				let e = a.exec(n[i++])[3], t = /^\[( |x)\]\s+(.*)$/i.exec(e);
				e = t ? `<input type="checkbox" disabled${t[1] === " " ? "" : " checked"}> ${C(t[2])}` : C(e), o.push(`<li${t ? " class=\"task\"" : ""}>${e}</li>`);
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
		r.push(`<p>${C(o.join(" "))}</p>`);
	}
	return r.join("\n");
}
// ../shared/live.ts
function ee(e, t, n, r, o) {
	let [s, c] = i(), [l, u] = i(""), [d, f] = i(!1), p = "", m = 0, h = (e) => `/p/${t}/${e}?path=${encodeURIComponent(r())}`, g = (e) => {
		p = String(e.etag ?? ""), c(() => e[n]), o?.(e);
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
			m === 0 && (r.etag === p ? o?.(r) : g(r)), u("");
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
		let t = s();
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
	return a(() => {
		document.removeEventListener("focusout", b), T(), clearTimeout(w);
	}), {
		data: s,
		error: l,
		saving: d,
		op: S,
		guess: C,
		reload: x
	};
}
var E;
function te(e) {
	return E ??= e.client.members().then((e) => e.members).catch(() => []);
}
var D = (e) => e.email.split("@")[0] ?? e.name;
function ne(e) {
	let t = e.replace(/[@._-]+/g, " ").trim().split(/\s+/);
	return ((t[0]?.[0] ?? "?") + (t[1]?.[0] ?? "")).toUpperCase();
}
function re(e) {
	let t = 0;
	for (let n of e) t = (t * 31 + n.charCodeAt(0)) % 360;
	return t;
}
var O = () => (/* @__PURE__ */ new Date()).toISOString().slice(0, 10);
function k(e, t = !1) {
	if (!e || t) return "";
	let n = O();
	return e < n ? "overdue" : e === n ? "due-today" : "";
}
function ie(e) {
	let t = /* @__PURE__ */ new Date(e + "T00:00:00");
	if (Number.isNaN(t.getTime())) return e;
	let n = /* @__PURE__ */ new Date(O() + "T00:00:00"), r = Math.round((t.getTime() - n.getTime()) / 864e5);
	return r === 0 ? "Today" : r === 1 ? "Tomorrow" : r === -1 ? "Yesterday" : t.toLocaleDateString(void 0, {
		day: "numeric",
		month: "short",
		year: t.getFullYear() === n.getFullYear() ? void 0 : "numeric"
	});
}
function A(e, t) {
	if (document.getElementById(e)) return;
	let n = document.createElement("style");
	n.id = e, n.textContent = t, document.head.append(n);
}
var j = (e) => "/f" + e.split("/").map(encodeURIComponent).join("/"), M = (e, t) => e.navigate(j(t));
async function N(e, t) {
	let n = /^stilla:\/\/f\/([0-9a-f-]{36})(.*)$/.exec(t);
	if (n) {
		let t = await e.fetch(`/api/fs/resolve?id=${n[1]}`);
		if (t.ok) {
			let n = await t.json();
			if (n.path) return M(e, n.path);
		}
	} else {
		if (t.startsWith("/")) return M(e, t.split("#")[0]);
		window.open(t, "_blank", "noopener");
	}
}
// src/types.ts
var ae = [
	"urgent",
	"high",
	"medium",
	"low"
], P = [
	"gray",
	"red",
	"orange",
	"yellow",
	"green",
	"teal",
	"blue",
	"purple",
	"pink"
], F = /* @__PURE__ */ y("<div class=kb-scrim>"), oe = /* @__PURE__ */ y("<span class=kb-tag>Archived"), se = /* @__PURE__ */ y("<input class=kb-template-name placeholder=\"Template name, Enter\">"), I = /* @__PURE__ */ y("<button type=button>Archive"), ce = /* @__PURE__ */ y("<form class=kb-new-label><input name=name placeholder=Label><select name=color></select><button type=submit>Add"), L = /* @__PURE__ */ y("<span class=kb-muted>"), le = /* @__PURE__ */ y("<textarea class=kb-desc rows=8 placeholder=\"Add a description (Markdown)…\">"), ue = /* @__PURE__ */ y("<span class=kb-muted>/<!>"), R = /* @__PURE__ */ y("<div class=kb-progress><div>"), de = /* @__PURE__ */ y("<section class=kb-section><h4>Links"), z = /* @__PURE__ */ y("<aside class=kb-drawer role=dialog><header class=kb-drawer-head><span class=kb-id></span><span class=kb-grow></span><!><button type=button class=danger>Delete</button><button type=button class=kb-icon title=\"Close (Esc)\">✕</button></header><textarea class=kb-drawer-title rows=1 aria-label=Title></textarea><div class=kb-props><label>Status</label><select></select><label>Assignees</label><div class=kb-chips><!><!></div><label>Labels</label><div class=kb-chips><!><!></div><label>Priority</label><select><option value>None</option></select><label>Due</label><span class=kb-due-row><input type=date></span></div><section class=kb-section><h4>Description<button type=button class=kb-link></button></h4></section><section class=kb-section><h4>Checklist</h4><!><input class=kb-check-add placeholder=\"+ Add an item\"></section><section class=kb-section><h4>Comments</h4><textarea class=kb-comment-input rows=2 placeholder=\"Write a comment… (Ctrl+Enter to send)\"></textarea></section><section class=kb-section><h4>Activity</h4><ul class=kb-activity>"), fe = /* @__PURE__ */ y("<button type=button title=\"Start new cards from this one\">Save as template"), pe = /* @__PURE__ */ y("<button type=button>Restore"), B = /* @__PURE__ */ y("<option>"), me = /* @__PURE__ */ y("<button type=button class=kb-chip><span class=kb-avatar>"), he = /* @__PURE__ */ y("<button type=button class=\"kb-chip on\">"), ge = /* @__PURE__ */ y("<button type=button>"), V = /* @__PURE__ */ y("<button type=button class=kb-link>+ label"), _e = /* @__PURE__ */ y("<div class=kb-md>"), H = /* @__PURE__ */ y("<div class=kb-check-row><input type=checkbox><input class=kb-check-text><button type=button class=kb-icon title=Remove>✕"), ve = /* @__PURE__ */ y("<div class=kb-link-row><span class=kb-tag></span><a href=#>"), U = /* @__PURE__ */ y("<div class=kb-comment><div class=kb-comment-head><b></b> <span class=kb-muted></span></div><div class=kb-md>"), ye = /* @__PURE__ */ y("<li><!> <span class=kb-muted>· ");
function W(n) {
	let r = () => n.card, a = () => !n.board.cards.some((e) => e.id === r().id), [o, u] = i(!1), [m, y] = i(!1), [b, x] = i(!1), S = (e) => n.run({
		op: "update_card",
		id: r().id,
		...e
	}), C = (e) => void S({ checklist: e }), w = (e, t) => {
		let n = e ?? [];
		return n.includes(t) ? n.filter((e) => e !== t) : [...n, t];
	}, ee = (e) => {
		let t = n.people.find((t) => D(t) === e || t.id === e);
		return t ? t.name || D(t) : e;
	};
	return [(() => {
		var e = F();
		return e._$$click = () => n.onClose(), e;
	})(), (() => {
		var i = z(), E = i.firstChild, te = E.firstChild, O = te.nextSibling, k = O.nextSibling, A = k.nextSibling, j = A.nextSibling, M = E.nextSibling, F = M.nextSibling, W = F.firstChild.nextSibling, G = W.nextSibling.nextSibling, K = G.firstChild, be = K.nextSibling, q = G.nextSibling.nextSibling, xe = q.firstChild, Se = xe.nextSibling, J = q.nextSibling.nextSibling;
		J.firstChild;
		var Ce = J.nextSibling.nextSibling, we = Ce.firstChild, Te = F.nextSibling, Ee = Te.firstChild.firstChild.nextSibling, Y = Te.nextSibling, De = Y.firstChild;
		De.firstChild;
		var X = De.nextSibling, Oe = X.nextSibling, Z = Y.nextSibling, ke = Z.firstChild.nextSibling, Ae = Z.nextSibling.firstChild.nextSibling;
		return i._$$keydown = (e) => {
			e.key === "Escape" && !(e.target instanceof HTMLTextAreaElement) && n.onClose();
		}, f(te, () => r().id), f(E, l(t, {
			get when() {
				return a();
			},
			get children() {
				return oe();
			}
		}), O), f(E, l(t, {
			get when() {
				return b();
			},
			get fallback() {
				var e = fe();
				return e._$$click = () => x(!0), e;
			},
			get children() {
				var e = se();
				return e._$$keydown = (e) => {
					e.key === "Escape" && x(!1), e.key === "Enter" && e.currentTarget.value.trim() && (n.run({
						op: "template_from_card",
						id: r().id,
						name: e.currentTarget.value.trim()
					}), x(!1));
				}, h(() => (e) => requestAnimationFrame(() => e.focus()), e), e;
			}
		}), k), f(E, l(t, {
			get when() {
				return !a();
			},
			get fallback() {
				var e = pe();
				return e._$$click = () => void n.run({
					op: "restore_card",
					id: r().id
				}), e;
			},
			get children() {
				var e = I();
				return e._$$click = () => (n.run({
					op: "archive_card",
					id: r().id
				}), n.onClose()), e;
			}
		}), A), A._$$click = (e) => {
			let t = e.currentTarget;
			t.dataset.armed ? (n.run({
				op: "delete_card",
				id: r().id
			}), n.onClose()) : (t.dataset.armed = "1", t.textContent = "Click again to delete", setTimeout(() => {
				delete t.dataset.armed, t.textContent = "Delete";
			}, 3e3));
		}, j._$$click = () => n.onClose(), M.addEventListener("change", (e) => {
			let t = e.currentTarget.value.trim();
			t && t !== r().title && S({ title: t });
		}), M._$$keydown = (e) => {
			e.key === "Enter" && (e.preventDefault(), e.currentTarget.blur());
		}, h(() => (e) => requestAnimationFrame(() => e.focus()), M), W.addEventListener("change", (e) => void n.run({
			op: "move_card",
			id: r().id,
			column: e.currentTarget.value
		})), f(W, l(e, {
			get each() {
				return n.board.columns;
			},
			children: (e) => (() => {
				var t = B();
				return f(t, () => e.name), d(() => e.id, (e) => {
					t.value = e;
				}), t;
			})()
		})), f(G, l(e, {
			get each() {
				return n.people;
			},
			children: (e) => (() => {
				var t = me(), n = t.firstChild;
				return t._$$click = () => void S({ assignees: w(r().assignees, D(e)) }), f(n, () => ne(D(e))), f(t, () => e.name || D(e), null), d(() => ({
					e: !!(r().assignees ?? []).includes(D(e)),
					t: `hsl(${re(D(e))} 55% 52%)`
				}), ({ e, t: r }, i) => {
					e !== i?.e && t.classList.toggle("on", e), r !== i?.t && v(n, "background", r);
				}), t;
			})()
		}), K), f(G, l(e, {
			get each() {
				return (r().assignees ?? []).filter((e) => !n.people.some((t) => D(t) === e));
			},
			children: (e) => (() => {
				var t = he();
				return t._$$click = () => void S({ assignees: w(r().assignees, e) }), f(t, () => ee(e)), t;
			})()
		}), be), f(q, l(e, {
			get each() {
				return n.board.labels ?? [];
			},
			children: (e) => (() => {
				var t = ge();
				return t._$$click = () => void S({ labels: w(r().labels, e.id) }), f(t, () => e.name ?? e.id), d(() => [
					"kb-label",
					`c-${e.color}`,
					{ off: !(r().labels ?? []).includes(e.id) }
				], (e, n) => {
					c(t, e, n);
				}), t;
			})()
		}), xe), f(q, l(t, {
			get when() {
				return m();
			},
			get fallback() {
				var e = V();
				return e._$$click = () => y(!0), e;
			},
			get children() {
				var t = ce(), i = t.firstChild, a = i.nextSibling;
				return t.addEventListener("submit", (e) => {
					e.preventDefault();
					let t = new FormData(e.currentTarget), i = String(t.get("name") ?? "").trim();
					if (!i) return;
					let a = i.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "label";
					n.run([{
						op: "set_label",
						id: a,
						name: i,
						color: String(t.get("color"))
					}, {
						op: "update_card",
						id: r().id,
						labels: [...r().labels ?? [], a]
					}]), y(!1);
				}), h(() => (e) => requestAnimationFrame(() => e.focus()), i), f(a, l(e, {
					each: P,
					children: (e) => (() => {
						var t = B();
						return t.value = e, f(t, e), t;
					})()
				})), t;
			}
		}), Se), J.addEventListener("change", (e) => void S({ priority: e.currentTarget.value || null })), f(J, l(e, {
			each: ae,
			children: (e) => (() => {
				var t = B();
				return t.value = e, f(t, () => e[0].toUpperCase() + e.slice(1)), t;
			})()
		}), null), we.addEventListener("change", (e) => void S({ due: e.currentTarget.value || null })), f(Ce, l(t, {
			get when() {
				return r().due;
			},
			get children() {
				var e = L();
				return f(e, () => ie(r().due)), e;
			}
		}), null), Ee._$$click = () => u(!o()), f(Ee, () => o() ? "Done" : "Edit"), f(Te, l(t, {
			get when() {
				return o() || !r().description;
			},
			get fallback() {
				var e = _e();
				return e._$$dblclick = () => u(!0), d(() => T(r().description ?? ""), (t) => {
					e.innerHTML = t;
				}), e;
			},
			get children() {
				var e = le();
				return e.addEventListener("blur", () => u(!1)), e.addEventListener("change", (e) => void S({ description: e.currentTarget.value })), d(() => r().description ?? "", (t) => {
					e.value = t ?? "";
				}), e;
			}
		}), null), f(De, l(t, {
			get when() {
				return (r().checklist ?? []).length;
			},
			get children() {
				var e = ue(), t = e.firstChild, n = t.nextSibling;
				return f(e, () => (r().checklist ?? []).filter((e) => e.done).length, t), f(e, () => (r().checklist ?? []).length, n), e;
			}
		}), null), f(Y, l(t, {
			get when() {
				return (r().checklist ?? []).length;
			},
			get children() {
				var e = R(), t = e.firstChild;
				return d(() => `${100 * (r().checklist ?? []).filter((e) => e.done).length / (r().checklist ?? []).length}%`, (e) => {
					v(t, "width", e);
				}), e;
			}
		}), X), f(Y, l(e, {
			get each() {
				return r().checklist ?? [];
			},
			children: (e, t) => (() => {
				var n = H(), i = n.firstChild, a = i.nextSibling, o = a.nextSibling;
				return i.addEventListener("change", (e) => C((r().checklist ?? []).map((n, r) => r === t() ? {
					...n,
					done: e.currentTarget.checked
				} : n))), a.addEventListener("change", (e) => C(e.currentTarget.value.trim() ? (r().checklist ?? []).map((n, r) => r === t() ? {
					...n,
					text: e.currentTarget.value
				} : n) : (r().checklist ?? []).filter((e, n) => n !== t()))), o._$$click = () => C((r().checklist ?? []).filter((e, n) => n !== t())), d(() => ({
					e: e.done,
					t: !!e.done,
					a: e.text
				}), ({ e, t, a: n }, r) => {
					i.checked = e, t !== r?.t && a.classList.toggle("done", t), a.value = n ?? "";
				}), n;
			})()
		}), Oe), Oe._$$keydown = (e) => {
			e.key === "Enter" && e.currentTarget.value.trim() && (C([...r().checklist ?? [], {
				text: e.currentTarget.value.trim(),
				done: !1
			}]), e.currentTarget.value = "");
		}, f(i, l(t, {
			get when() {
				return (r().links ?? []).length;
			},
			get children() {
				var t = de();
				return t.firstChild, f(t, l(e, {
					get each() {
						return r().links ?? [];
					},
					children: (e) => (() => {
						var t = ve(), r = t.firstChild, i = r.nextSibling;
						return f(r, () => e.kind), i._$$click = (t) => (t.preventDefault(), void N(n.sdk, e.ref)), s(i), f(i, (() => {
							var t = p(() => !!e.ref.includes("#"));
							return () => t() ? e.ref.split("#").pop() : e.ref;
						})()), t;
					})()
				}), null), t;
			}
		}), Z), f(Z, l(e, {
			get each() {
				return r().comments ?? [];
			},
			children: (e) => (() => {
				var t = U(), n = t.firstChild, r = n.firstChild, i = r.nextSibling.nextSibling, a = n.nextSibling;
				return f(r, (() => {
					var t = p(() => !!e.by);
					return () => t() ? ee(e.by) : "Someone";
				})()), f(i, () => new Date(e.at).toLocaleString()), d(() => T(e.body), (e) => {
					a.innerHTML = e;
				}), t;
			})()
		}), ke), ke._$$keydown = (e) => {
			e.key === "Enter" && (e.ctrlKey || e.metaKey) && e.currentTarget.value.trim() && (n.run({
				op: "comment",
				id: r().id,
				body: e.currentTarget.value
			}), e.currentTarget.value = "");
		}, f(Ae, l(e, {
			get each() {
				return [...r().history ?? []].reverse();
			},
			children: (e) => (() => {
				var t = ye(), n = t.firstChild, r = n.nextSibling, i = r.nextSibling;
				return i.firstChild, f(t, (() => {
					var t = p(() => !!e.by);
					return () => t() ? ee(e.by) + " " : "";
				})(), n), f(t, () => e.what, r), f(i, () => new Date(e.at).toLocaleString(), null), t;
			})()
		})), d(() => ({
			e: `Card ${r().id}`,
			t: r().title,
			a: r().column,
			o: a(),
			i: r().priority ?? "",
			n: r().due ?? ""
		}), ({ e, t, a: n, o: r, i: a, n: o }, s) => {
			e !== s?.e && g(i, "aria-label", e), M.value = t ?? "", _(W, "value", n), r !== s?.o && g(W, "disabled", r), _(J, "value", a), we.value = o ?? "";
		}), i;
	})()];
}
u([
	"click",
	"keydown",
	"dblclick"
]);
// src/rank.ts
var G = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz", K = (e) => e === void 0 ? 0 : Math.max(0, G.indexOf(e));
function be(e, t) {
	return q(e ?? "", t || void 0);
}
function q(e, t) {
	if (t !== void 0) {
		let n = 0;
		for (; n < t.length && (e[n] ?? "0") === t[n];) n++;
		if (n > 0) return t.slice(0, n) + q(e.slice(n), t.slice(n));
	}
	let n = K(e[0]), r = t === void 0 ? 62 : K(t[0]);
	return r - n > 1 ? G[Math.min(Math.ceil((n + r) / 2), r - 1)] : t !== void 0 && t.length > 1 ? t[0] : G[n] + q(e.slice(1));
}
// src/Board.tsx
var xe = /* @__PURE__ */ y("<input class=kb-col-input>"), Se = /* @__PURE__ */ y("<header class=kb-col-head><span class=kb-count><!><!></span><button type=button class=kb-icon title=\"Column options\">⋯</button><!>"), J = /* @__PURE__ */ y("<span class=kb-done-mark title=\"Cards here are done\">✓"), Ce = /* @__PURE__ */ y("<h3 class=kb-col-name title=\"Double-click to rename\"><!><!>"), we = /* @__PURE__ */ y("<button type=button>← Move left"), Te = /* @__PURE__ */ y("<button type=button>Move right →"), Ee = /* @__PURE__ */ y("<button type=button class=danger>Delete column (cards move left)"), Y = /* @__PURE__ */ y("<div class=kb-menu><button type=button>Rename</button><label class=kb-menu-row>WIP limit<input type=number min=0 placeholder=none></label><button type=button></button><!><!><!>"), De = /* @__PURE__ */ y("<div class=kb-labels>"), X = /* @__PURE__ */ y("<span>"), Oe = /* @__PURE__ */ y("<span>📅 "), Z = /* @__PURE__ */ y("<span class=kb-check>☑ <!>/<!>"), ke = /* @__PURE__ */ y("<span class=kb-comments>💬 "), Ae = /* @__PURE__ */ y("<span class=kb-req title=\"Linked to a requirement\">⛓"), je = /* @__PURE__ */ y("<article class=kb-card tabindex=0 draggable=true><div class=kb-card-title></div><div class=kb-card-meta><span class=kb-id></span><!><!><!><!><span class=kb-avatars>"), Me = /* @__PURE__ */ y("<span class=kb-avatar>"), Ne = /* @__PURE__ */ y("<textarea class=kb-add-input placeholder=\"Card title… (Enter to add, Esc to stop)\"rows=2>"), Pe = /* @__PURE__ */ y("<select class=kb-template-pick title=\"New card from a template\"><option value>From template…"), Fe = /* @__PURE__ */ y("<div class=kb-add-row><button type=button class=kb-add>+ Add a card"), Ie = /* @__PURE__ */ y("<option>"), Le = /* @__PURE__ */ y("<div class=kb-link-notice role=status><span></span><button type=button aria-label=\"Dismiss message\">×"), Re = /* @__PURE__ */ y("<div class=kb-bulk> selected — move to<button type=button>Archive</button><button type=button class=kb-link>Clear"), ze = /* @__PURE__ */ y("<p class=kb-error>"), Be = /* @__PURE__ */ y("<div class=kb-app><div class=kb-toolbar><input class=kb-search type=search placeholder=\"Filter cards…\"><button type=button class=kb-tb title=\"Only cards assigned to me\">Mine</button><label class=kb-tb-select>Swimlanes<select><option value=none>None</option><option value=assignee>Assignee</option><option value=label>Label</option><option value=priority>Priority</option></select></label><div class=kb-seg><button type=button>Board</button><button type=button>Table</button></div><button type=button class=kb-tb>Archive (<!>)</button><span class=kb-sync></span></div><!><!><!><!><!>"), Ve = /* @__PURE__ */ y("<input class=kb-title aria-label=\"Board title\">"), He = /* @__PURE__ */ y("<button type=button>"), Ue = /* @__PURE__ */ y("<p class=kb-loading>Loading board…"), We = /* @__PURE__ */ y("<div class=kb-board>"), Ge = /* @__PURE__ */ y("<h4 class=kb-lane-title>"), Ke = /* @__PURE__ */ y("<div class=\"kb-column kb-new-col\"><input class=kb-add-col placeholder=\"+ Add a column\">"), qe = /* @__PURE__ */ y("<section class=kb-lane><div class=kb-columns><!><!>"), Je = /* @__PURE__ */ y("<div class=kb-drop-line>"), Ye = /* @__PURE__ */ y("<div class=kb-column><div class=kb-cards><!><!><!>"), Xe = /* @__PURE__ */ y("<aside class=kb-archive><h3>Archived cards"), Ze = /* @__PURE__ */ y("<p class=kb-muted>Nothing archived."), Qe = /* @__PURE__ */ y("<div class=kb-archived><span class=kb-id></span> <button type=button>Restore"), $e = /* @__PURE__ */ y("<th>"), et = /* @__PURE__ */ y("<table class=kb-table><thead><tr><!><!><th>Assignees</th><th>Labels</th><!><!></tr></thead><tbody>"), tt = /* @__PURE__ */ y("<tr tabindex=0><td class=kb-id></td><td></td><td></td><td></td><td></td><td></td><td>");
function nt(a) {
	let s = ee(a.sdk, "kanban", "board", () => a.path), [u, y] = i([]);
	o(() => {
		te(a.sdk).then(y);
	});
	let [b, x] = i(""), [S, C] = i(!1), [w, T] = i("none"), [E, D] = i("board"), [O, A] = i(), [j, M] = i(/* @__PURE__ */ new Set()), [N, ae] = i(!1), P = new URLSearchParams(window.location.search).get("card")?.trim() ?? "", [F, oe] = i(""), se = !P, [I, ce] = i(), [L, le] = i(), [ue, R] = i(), [de, z] = i(), [fe, pe] = i(), [B, me] = i("");
	n(() => s.data(), (e) => {
		if (!e || se) return;
		se = !0;
		let t = P.toLocaleLowerCase(), n = e.cards.find((e) => e.id.toLocaleLowerCase() === t), r = e.archive?.find((e) => e.id.toLocaleLowerCase() === t), i = n ?? r;
		i ? (r && ae(!0), A(i.id)) : oe(`Card “${P}” was not found on this board.`);
	});
	let [he, ge] = i("");
	o(() => {
		a.sdk.client.me().then((e) => ge(e.email.split("@")[0] ?? "")).catch(() => {});
	});
	let V = (e) => s.op(e).catch((e) => (me(e instanceof Error ? e.message : String(e)), setTimeout(() => me(""), 4e3), [])), _e = (e) => {
		let t = b().trim().toLowerCase();
		return S() && !(e.assignees ?? []).includes(he()) ? !1 : !t || e.id.toLowerCase().includes(t) || e.title.toLowerCase().includes(t) || (e.labels ?? []).some((e) => e.includes(t)) || (e.assignees ?? []).some((e) => e.toLowerCase().includes(t));
	}, H = (e, t) => (s.data()?.cards ?? []).filter((n) => n.column === e && _e(n) && (!t || t.match(n))).sort((e, t) => e.rank < t.rank ? -1 : +(e.rank > t.rank)), ve = r(() => {
		let e = s.data();
		if (!e || w() === "none") return [{
			key: "",
			title: "",
			match: () => !0
		}];
		let t = e.cards;
		return w() === "assignee" ? [...[...new Set(t.flatMap((e) => e.assignees ?? []))].sort().map((e) => ({
			key: e,
			title: e,
			match: (t) => (t.assignees ?? [])[0] === e
		})), {
			key: "-",
			title: "Unassigned",
			match: (e) => !(e.assignees ?? []).length
		}] : w() === "label" ? [...[...new Set(t.flatMap((e) => e.labels ?? []))].sort().map((e) => ({
			key: e,
			title: U(e),
			match: (t) => (t.labels ?? [])[0] === e
		})), {
			key: "-",
			title: "No label",
			match: (e) => !(e.labels ?? []).length
		}] : [...[
			"urgent",
			"high",
			"medium",
			"low"
		].map((e) => ({
			key: e,
			title: e[0].toUpperCase() + e.slice(1),
			match: (t) => t.priority === e
		})), {
			key: "-",
			title: "No priority",
			match: (e) => !e.priority
		}];
	}), U = (e) => s.data()?.labels?.find((t) => t.id === e)?.name ?? e, ye = (e) => s.data()?.labels?.find((t) => t.id === e)?.color ?? "gray", G = (e, t, n, r) => {
		s.guess((r) => {
			let i = r.cards.find((t) => t.id === e);
			if (!i) return;
			i.column = t;
			let a = r.cards.filter((n) => n.column === t && n.id !== e).sort((e, t) => e.rank < t.rank ? -1 : 1), o = n ? a.findIndex((e) => e.id === n) : a.length;
			i.rank = be(a[o - 1]?.rank, a[o]?.rank);
		});
		let i = [{
			op: "move_card",
			id: e,
			column: t,
			before: n ?? null
		}];
		if (r !== void 0 && w() !== "none") {
			let t = s.data()?.cards.find((t) => t.id === e), n = r === "-" ? null : r;
			w() === "assignee" && t && (t.assignees ?? [])[0] !== (n ?? void 0) && i.push({
				op: "update_card",
				id: e,
				assignees: n ? [n, ...(t.assignees ?? []).filter((e) => e !== n)] : []
			}), w() === "label" && t && (t.labels ?? [])[0] !== (n ?? void 0) && i.push({
				op: "update_card",
				id: e,
				labels: n ? [n, ...(t.labels ?? []).filter((e) => e !== n)] : []
			}), w() === "priority" && t && (t.priority ?? null) !== n && i.push({
				op: "update_card",
				id: e,
				priority: n
			});
		}
		V(i);
	}, K = (e, t) => {
		let n = s.data();
		if (!n) return;
		let r = n.columns.findIndex((e) => e.id === t.column);
		if (e.key === "Enter") {
			e.preventDefault(), A(t.id);
			return;
		}
		if (!e.altKey) return;
		let i = H(t.column), a = i.findIndex((e) => e.id === t.id), o;
		e.key === "ArrowLeft" && r > 0 && (o = [n.columns[r - 1].id, void 0]), e.key === "ArrowRight" && r < n.columns.length - 1 && (o = [n.columns[r + 1].id, void 0]), e.key === "ArrowUp" && a > 0 && (o = [t.column, i[a - 1].id]), e.key === "ArrowDown" && a < i.length - 1 && (o = [t.column, i[a + 2]?.id]), o && (e.preventDefault(), G(t.id, o[0], o[1]), requestAnimationFrame(() => document.querySelector(`.kb-card[data-id="${t.id}"]`)?.focus()));
	}, q = (e, t, n) => {
		if (!I()) return;
		e.preventDefault(), e.dataTransfer.dropEffect = "move";
		let r = [...e.currentTarget.querySelectorAll(".kb-card:not(.dragging)")].find((t) => {
			let n = t.getBoundingClientRect();
			return e.clientY < n.top + n.height / 2;
		});
		le({
			column: t,
			before: r?.dataset.id,
			lane: n
		});
	}, $e = (e) => {
		e.preventDefault();
		let t = I(), n = L();
		if (ce(void 0), le(void 0), !t || !n) return;
		let r = j().has(t) ? [...j()] : [t];
		for (let e of r) G(e, n.column, n.before === e ? void 0 : n.before, n.lane);
	}, et = async (e, t, n) => {
		let r = {
			op: "create_card",
			title: t,
			column: e
		};
		n && n !== "-" && (w() === "assignee" && (r.assignees = [n]), w() === "label" && (r.labels = [n]), w() === "priority" && (r.priority = n)), await V(r);
	}, tt = (e) => {
		for (let t of j()) G(t, e);
		M(/* @__PURE__ */ new Set());
	}, nt = (e) => {
		let t = new Set(j());
		t.has(e) ? t.delete(e) : t.add(e), M(t);
	}, it = (e) => (() => {
		var n = Se(), r = n.firstChild, i = r.firstChild, a = i.nextSibling, o = r.nextSibling, s = o.nextSibling;
		return f(n, l(t, {
			get when() {
				return de() === e.col.id;
			},
			get fallback() {
				var n = Ce(), r = n.firstChild, i = r.nextSibling;
				return n._$$dblclick = () => z(e.col.id), f(n, () => e.col.name, r), f(n, l(t, {
					get when() {
						return e.col.done;
					},
					get children() {
						return J();
					}
				}), i), n;
			},
			get children() {
				var t = xe();
				return t.addEventListener("blur", (t) => {
					let n = t.currentTarget.value.trim();
					z(void 0), n && n !== e.col.name && V({
						op: "update_column",
						id: e.col.id,
						name: n
					});
				}), t._$$keydown = (e) => {
					e.key === "Enter" && e.currentTarget.blur(), e.key === "Escape" && z(void 0);
				}, h(() => (e) => requestAnimationFrame(() => e.select()), t), d(() => e.col.name, (e) => {
					t.value = e ?? "";
				}), t;
			}
		}), r), f(r, () => e.count, i), f(r, (() => {
			var t = p(() => !!e.col.wip);
			return () => t() ? ` / ${e.col.wip}` : "";
		})(), a), o._$$click = () => pe(fe() === e.col.id ? void 0 : e.col.id), f(n, l(t, {
			get when() {
				return fe() === e.col.id;
			},
			get children() {
				return l(at, { get col() {
					return e.col;
				} });
			}
		}), s), d(() => ({
			e: !!(e.col.wip && e.count > e.col.wip),
			t: e.col.wip ? `WIP limit ${e.col.wip}` : "Cards"
		}), ({ e, t }, n) => {
			e !== n?.e && r.classList.toggle("over", e), t !== n?.t && g(r, "title", t);
		}), n;
	})(), at = (e) => {
		let n = () => s.data(), r = () => n().columns.findIndex((t) => t.id === e.col.id), i = () => pe(void 0);
		var a = Y(), o = a.firstChild, c = o.nextSibling, u = c.firstChild.nextSibling, p = c.nextSibling, m = p.nextSibling, h = m.nextSibling, g = h.nextSibling;
		return a.addEventListener("mouseleave", i), o._$$click = () => (z(e.col.id), i()), u.addEventListener("change", (t) => void V({
			op: "update_column",
			id: e.col.id,
			wip: Number(t.currentTarget.value) || null
		})), p._$$click = () => (V({
			op: "update_column",
			id: e.col.id,
			done: !e.col.done
		}), i()), f(p, () => e.col.done ? "Not a done column" : "Mark as done column"), f(a, l(t, {
			get when() {
				return r() > 0;
			},
			get children() {
				var t = we();
				return t._$$click = () => (V({
					op: "move_column",
					id: e.col.id,
					index: r() - 1
				}), i()), t;
			}
		}), m), f(a, l(t, {
			get when() {
				return r() < n().columns.length - 1;
			},
			get children() {
				var t = Te();
				return t._$$click = () => (V({
					op: "move_column",
					id: e.col.id,
					index: r() + 1
				}), i()), t;
			}
		}), h), f(a, l(t, {
			get when() {
				return n().columns.length > 1;
			},
			get children() {
				var t = Ee();
				return t._$$click = () => (V({
					op: "delete_column",
					id: e.col.id
				}), i()), t;
			}
		}), g), d(() => e.col.wip ?? "", (e) => {
			u.value = e ?? "";
		}), a;
	}, ot = (n) => {
		let r = () => n.card, i = () => r().checklist ?? [], a = () => s.data()?.columns.find((e) => e.id === r().column)?.done ?? !1;
		var o = je(), u = o.firstChild, h = u.nextSibling, _ = h.firstChild, y = _.nextSibling, b = y.nextSibling, x = b.nextSibling, S = x.nextSibling, C = S.nextSibling;
		return o._$$keydown = (e) => K(e, r()), o._$$click = (e) => {
			e.shiftKey || e.metaKey || e.ctrlKey ? (e.preventDefault(), nt(r().id)) : A(r().id);
		}, o.addEventListener("dragend", () => {
			ce(void 0), le(void 0);
		}), o.addEventListener("dragstart", (e) => {
			e.dataTransfer.setData("text/plain", r().id), e.dataTransfer.effectAllowed = "move", ce(r().id);
		}), f(o, l(t, {
			get when() {
				return (r().labels ?? []).length;
			},
			get children() {
				var t = De();
				return f(t, l(e, {
					get each() {
						return r().labels ?? [];
					},
					children: (e) => (() => {
						var t = X();
						return f(t, () => U(e)), d(() => `kb-label c-${ye(e)}`, (e, n) => {
							c(t, e, n);
						}), t;
					})()
				})), t;
			}
		}), u), f(u, () => r().title), f(_, () => r().id), f(h, l(t, {
			get when() {
				return r().priority;
			},
			get children() {
				var e = X();
				return f(e, (() => {
					var e = p(() => r().priority === "urgent");
					return () => e() ? "‼" : p(() => r().priority === "high")() ? "↑" : r().priority === "low" ? "↓" : "–";
				})()), d(() => ({
					e: `kb-prio p-${r().priority}`,
					t: `Priority: ${r().priority}`
				}), ({ e: t, t: n }, r) => {
					c(e, t, r?.e), n !== r?.t && g(e, "title", n);
				}), e;
			}
		}), y), f(h, l(t, {
			get when() {
				return r().due;
			},
			get children() {
				var e = Oe();
				return e.firstChild, f(e, () => ie(r().due), null), d(() => m(["kb-due", k(r().due, a())]), (t, n) => {
					c(e, t, n);
				}), e;
			}
		}), b), f(h, l(t, {
			get when() {
				return i().length;
			},
			get children() {
				var e = Z(), t = e.firstChild.nextSibling, n = t.nextSibling.nextSibling;
				return f(e, () => i().filter((e) => e.done).length, t), f(e, () => i().length, n), d(() => !!i().every((e) => e.done), (t) => {
					e.classList.toggle("all", t);
				}), e;
			}
		}), x), f(h, l(t, {
			get when() {
				return (r().comments ?? []).length;
			},
			get children() {
				var e = ke();
				return e.firstChild, f(e, () => (r().comments ?? []).length, null), e;
			}
		}), S), f(h, l(t, {
			get when() {
				return (r().links ?? []).some((e) => e.kind === "requirement");
			},
			get children() {
				return Ae();
			}
		}), C), f(C, l(e, {
			get each() {
				return r().assignees ?? [];
			},
			children: (e) => (() => {
				var t = Me();
				return g(t, "title", e), f(t, () => ne(e)), d(() => `hsl(${re(e)} 55% 52%)`, (e) => {
					v(t, "background", e);
				}), t;
			})()
		})), d(() => ({
			e: I() === r().id,
			t: !!j().has(r().id),
			a: !!a(),
			o: r().id
		}), ({ e, t, a: n, o: r }, i) => {
			e !== i?.e && o.classList.toggle("dragging", e), t !== i?.t && o.classList.toggle("selected", t), n !== i?.a && o.classList.toggle("done", n), r !== i?.o && g(o, "data-id", r);
		}), o;
	}, st = (n) => {
		let r = () => `${n.column}|${n.lane ?? ""}`;
		return l(t, {
			get when() {
				return ue() === r();
			},
			get fallback() {
				var i = Fe(), a = i.firstChild;
				return a._$$click = () => R(r()), f(i, l(t, {
					get when() {
						return (s.data()?.templates ?? []).length;
					},
					get children() {
						var t = Pe();
						return t.firstChild, t.addEventListener("change", (e) => {
							let t = e.currentTarget.value;
							e.currentTarget.value = "", t && V({
								op: "create_card",
								title: "",
								template: t,
								column: n.column
							});
						}), _(t, "value", ""), f(t, l(e, {
							get each() {
								return s.data()?.templates ?? [];
							},
							children: (e) => (() => {
								var t = Ie();
								return f(t, () => e.name), d(() => e.name, (e) => {
									t.value = e;
								}), t;
							})()
						}), null), t;
					}
				}), null), i;
			},
			get children() {
				var e = Ne();
				return e.addEventListener("blur", (e) => {
					let t = e.currentTarget.value.trim();
					t && et(n.column, t, n.lane), R(void 0);
				}), e._$$keydown = (e) => {
					if (e.key === "Escape" && R(void 0), e.key === "Enter" && !e.shiftKey) {
						e.preventDefault();
						let t = e.currentTarget.value.trim();
						t && et(n.column, t, n.lane), e.currentTarget.value = "";
					}
				}, h(() => (e) => requestAnimationFrame(() => e.focus()), e), e;
			}
		});
	}, ct = r(() => {
		let e = O(), t = s.data();
		if (e && t) return t.cards.find((t) => t.id === e) ?? t.archive?.find((t) => t.id === e);
	});
	var Q = Be(), lt = Q.firstChild, ut = lt.firstChild, dt = ut.nextSibling, ft = dt.nextSibling, pt = ft.firstChild.nextSibling, mt = ft.nextSibling, ht = mt.firstChild, gt = ht.nextSibling, $ = mt.nextSibling, _t = $.firstChild.nextSibling;
	_t.nextSibling;
	var vt = $.nextSibling, yt = lt.nextSibling, bt = yt.nextSibling, xt = bt.nextSibling, St = xt.nextSibling, Ct = St.nextSibling;
	return Q.addEventListener("dragover", (e) => I() && e.preventDefault()), f(Q, l(t, {
		get when() {
			return F();
		},
		get children() {
			var e = Le(), t = e.firstChild, n = t.nextSibling;
			return f(t, F), n._$$click = () => oe(""), e;
		}
	}), lt), f(lt, l(t, {
		get when() {
			return s.data();
		},
		children: (e) => (() => {
			var t = Ve();
			return t.addEventListener("change", (e) => void V({
				op: "set_board",
				title: e.currentTarget.value
			})), d(() => e().title, (e) => {
				t.value = e ?? "";
			}), t;
		})()
	}), ut), ut._$$input = (e) => x(e.currentTarget.value), dt._$$click = () => C(!S()), pt.addEventListener("change", (e) => T(e.currentTarget.value)), ht._$$click = () => D("board"), gt._$$click = () => D("table"), $._$$click = () => ae(!N()), f($, () => s.data()?.archive?.length ?? 0, _t), f(vt, () => s.saving() ? "Saving…" : "Saved"), f(Q, l(t, {
		get when() {
			return j().size;
		},
		get children() {
			var t = Re(), n = t.firstChild, r = n.nextSibling, i = r.nextSibling;
			return f(t, () => j().size, n), f(t, l(e, {
				get each() {
					return s.data()?.columns ?? [];
				},
				children: (e) => (() => {
					var t = He();
					return t._$$click = () => tt(e.id), f(t, () => e.name), t;
				})()
			}), r), r._$$click = () => (V([...j()].map((e) => ({
				op: "archive_card",
				id: e
			}))), M(/* @__PURE__ */ new Set())), i._$$click = () => M(/* @__PURE__ */ new Set()), t;
		}
	}), yt), f(Q, l(t, {
		get when() {
			return B() || s.error();
		},
		get children() {
			var e = ze();
			return f(e, () => B() || s.error()), e;
		}
	}), bt), f(Q, l(t, {
		get when() {
			return s.data();
		},
		get fallback() {
			return Ue();
		},
		children: (n) => l(t, {
			get when() {
				return E() === "board";
			},
			get fallback() {
				return l(rt, {
					get board() {
						return n();
					},
					visible: _e,
					onOpen: A,
					labelName: U
				});
			},
			get children() {
				var r = We();
				return r.addEventListener("drop", $e), f(r, l(e, {
					get each() {
						return ve();
					},
					children: (r) => (() => {
						var i = qe(), a = i.firstChild, o = a.firstChild, s = o.nextSibling;
						return f(i, l(t, {
							get when() {
								return r.title;
							},
							get children() {
								var e = Ge();
								return f(e, () => r.title), e;
							}
						}), a), f(a, l(e, {
							get each() {
								return n().columns;
							},
							children: (n) => {
								let i = () => H(n.id, w() === "none" ? void 0 : r);
								var a = Ye(), o = a.firstChild, s = o.firstChild, c = s.nextSibling, u = c.nextSibling;
								return f(a, l(it, {
									col: n,
									get count() {
										return H(n.id).length;
									}
								}), o), o.addEventListener("drop", $e), o.addEventListener("dragover", (e) => q(e, n.id, w() === "none" ? void 0 : r.key)), f(o, l(e, {
									get each() {
										return i();
									},
									children: (e) => [l(t, {
										get when() {
											return p(() => L()?.column === n.id && L()?.before === e.id)() ? I() !== e.id : L()?.column === n.id && L()?.before === e.id;
										},
										get children() {
											return Je();
										}
									}), l(ot, { card: e })]
								}), s), f(o, l(t, {
									get when() {
										return p(() => !(L()?.column !== n.id || L()?.before))() ? w() === "none" || L()?.lane === r.key : L()?.column === n.id && !L()?.before;
									},
									get children() {
										return Je();
									}
								}), c), f(o, l(st, {
									get column() {
										return n.id;
									},
									get lane() {
										return p(() => w() === "none")() ? void 0 : r.key;
									}
								}), u), d(() => ({
									e: L()?.column === n.id && L()?.lane === (w() === "none" ? void 0 : r.key),
									t: n.id
								}), ({ e, t }, n) => {
									e !== n?.e && a.classList.toggle("drop-here", e), t !== n?.t && g(a, "data-column", t);
								}), a;
							}
						}), o), f(a, l(t, {
							get when() {
								return !r.key || r === ve()[0];
							},
							get children() {
								var e = Ke(), t = e.firstChild;
								return t._$$keydown = (e) => {
									e.key === "Enter" && e.currentTarget.value.trim() && (V({
										op: "add_column",
										name: e.currentTarget.value.trim()
									}), e.currentTarget.value = "");
								}, e;
							}
						}), s), i;
					})()
				})), r;
			}
		})
	}), xt), f(Q, l(t, {
		get when() {
			return p(() => !!N())() ? s.data() : N();
		},
		children: (n) => (() => {
			var r = Xe();
			return r.firstChild, f(r, l(t, {
				get when() {
					return (n().archive ?? []).length;
				},
				get fallback() {
					return Ze();
				},
				get children() {
					return l(e, {
						get each() {
							return n().archive ?? [];
						},
						children: (e) => (() => {
							var t = Qe(), n = t.firstChild, r = n.nextSibling.nextSibling;
							return f(n, () => e.id), f(t, () => e.title, r), r._$$click = () => void V({
								op: "restore_card",
								id: e.id
							}), t;
						})()
					});
				}
			}), null), r;
		})()
	}), St), f(Q, l(t, {
		get when() {
			return ct();
		},
		children: (e) => l(W, {
			get card() {
				return e();
			},
			get board() {
				return s.data();
			},
			get people() {
				return u();
			},
			get sdk() {
				return a.sdk;
			},
			run: V,
			onClose: () => A(void 0)
		})
	}), Ct), d(() => ({
		e: b(),
		t: !!S(),
		a: w(),
		o: E() === "board",
		i: E() === "table",
		n: !!N(),
		s: !!s.saving()
	}), ({ e, t, a: n, o: r, i, n: a, s: o }, s) => {
		ut.value = e ?? "", t !== s?.t && dt.classList.toggle("on", t), _(pt, "value", n), r !== s?.o && ht.classList.toggle("on", r), i !== s?.i && gt.classList.toggle("on", i), a !== s?.n && $.classList.toggle("on", a), o !== s?.s && vt.classList.toggle("saving", o);
	}), Q;
}
function rt(t) {
	let [n, a] = i("column"), o = [
		"urgent",
		"high",
		"medium",
		"low"
	], s = r(() => {
		let e = (e) => t.board.columns.findIndex((t) => t.id === e.column), r = (e) => Number(e.id.split("-").pop()) || 0, i = t.board.cards.filter(t.visible), a = n();
		return i.sort((t, n) => a === "id" ? r(t) - r(n) : a === "title" ? t.title.localeCompare(n.title) : a === "due" ? (t.due ?? "9999").localeCompare(n.due ?? "9999") : a === "priority" ? (o.indexOf(t.priority ?? "") + 5) % 9 - (o.indexOf(n.priority ?? "") + 5) % 9 : e(t) - e(n) || (t.rank < n.rank ? -1 : 1));
	}), u = (e) => (() => {
		var t = $e();
		return t._$$click = () => a(e.k), f(t, () => e.children), d(() => n() === e.k, (e) => {
			t.classList.toggle("sorted", e);
		}), t;
	})();
	var h = et(), g = h.firstChild, _ = g.firstChild, v = _.firstChild, y = v.nextSibling, b = y.nextSibling, x = b.nextSibling.nextSibling, S = x.nextSibling, C = g.nextSibling;
	return f(_, l(u, {
		k: "id",
		children: "ID"
	}), v), f(_, l(u, {
		k: "title",
		children: "Title"
	}), y), f(_, l(u, {
		k: "column",
		children: "Status"
	}), b), f(_, l(u, {
		k: "priority",
		children: "Priority"
	}), x), f(_, l(u, {
		k: "due",
		children: "Due"
	}), S), f(C, l(e, {
		get each() {
			return s();
		},
		children: (e) => (() => {
			var n = tt(), r = n.firstChild, i = r.nextSibling, a = i.nextSibling, o = a.nextSibling, s = o.nextSibling, l = s.nextSibling, u = l.nextSibling;
			return n._$$keydown = (n) => n.key === "Enter" && t.onOpen(e.id), n._$$click = () => t.onOpen(e.id), f(r, () => e.id), f(i, () => e.title), f(a, () => t.board.columns.find((t) => t.id === e.column)?.name), f(o, () => (e.assignees ?? []).join(", ")), f(s, () => (e.labels ?? []).map(t.labelName).join(", ")), f(l, () => e.priority ?? ""), f(u, (() => {
				var t = p(() => !!e.due);
				return () => t() ? ie(e.due) : "";
			})()), d(() => m(k(e.due)), (e, t) => {
				c(u, e, t);
			}), n;
		})()
	})), h;
}
// src/index.tsx
u([
	"keydown",
	"click",
	"dblclick",
	"input"
]), A("stilla-kanban-css", ".kb-app{flex-direction:column;height:100%;min-height:0;display:flex;position:relative}.kb-toolbar{border-bottom:1px solid var(--border);flex-wrap:wrap;align-items:center;gap:8px;padding:10px 16px;display:flex}.kb-title{border-radius:var(--radius-sm);background:0 0;border:1px solid #0000;flex:0 280px;min-width:120px;padding:3px 6px;font-size:18px;font-weight:650}.kb-title:hover,.kb-title:focus{border-color:var(--border);outline:none}.kb-search{border:1px solid var(--border);border-radius:var(--radius-sm);background:var(--bg);width:180px;padding:4px 8px}.kb-tb,.kb-seg button,.kb-bulk button,.kb-drawer-head button,.kb-archived button,.kb-new-label button{border:1px solid var(--border);background:var(--bg);border-radius:var(--radius-sm);cursor:pointer;padding:3px 9px;font-size:13px}.kb-tb:hover,.kb-seg button:hover,.kb-bulk button:hover,.kb-drawer-head button:hover{background:var(--bg-hover)}.kb-tb.on,.kb-seg button.on{background:var(--bg-selected);border-color:var(--accent)}.kb-seg{display:inline-flex}.kb-seg button{border-radius:0}.kb-seg button:first-child{border-radius:var(--radius-sm) 0 0 var(--radius-sm)}.kb-seg button:last-child{border-radius:0 var(--radius-sm) var(--radius-sm) 0;border-left:0}.kb-tb-select{color:var(--fg-muted);align-items:center;gap:6px;font-size:13px;display:inline-flex}.kb-tb-select select{border:1px solid var(--border);border-radius:var(--radius-sm);background:var(--bg);padding:2px 4px}.kb-sync{color:var(--fg-faint);margin-left:auto;font-size:12px}.kb-sync.saving{color:var(--accent)}.kb-error{color:var(--danger);margin:8px 16px 0;font-size:13px}.kb-link-notice{border:1px solid color-mix(in srgb, var(--accent) 24%, var(--border));border-radius:var(--radius-sm);color:var(--fg-muted);background:color-mix(in srgb, var(--accent) 7%, var(--bg));justify-content:space-between;align-items:center;gap:12px;margin:8px 16px 0;padding:8px 10px;font-size:12px;display:flex}.kb-link-notice button{width:24px;height:24px;color:var(--fg-muted);cursor:pointer;background:0 0;border:0;border-radius:5px;flex:none;place-items:center;font-size:17px;display:grid}.kb-link-notice button:hover{color:var(--fg);background:var(--bg-hover)}.kb-link-notice button:focus-visible{outline:2px solid var(--accent);outline-offset:2px}.kb-loading,.kb-muted{color:var(--fg-muted);font-size:13px}.kb-loading{padding:24px}.kb-bulk{background:var(--bg-selected);flex-wrap:wrap;align-items:center;gap:6px;padding:6px 16px;font-size:13px;display:flex}.kb-link{color:var(--accent);cursor:pointer;background:0 0;border:0;padding:0 4px;font-size:12px}.kb-board{flex:1;padding:12px 16px 24px;overflow:auto}.kb-lane+.kb-lane{margin-top:14px}.kb-lane-title{color:var(--fg-muted);text-transform:uppercase;letter-spacing:.03em;margin:0 0 6px;font-size:13px;font-weight:600}.kb-columns{align-items:flex-start;gap:12px;display:flex}.kb-column{background:var(--bg-sidebar);border-radius:var(--radius);flex-direction:column;flex:0 0 272px;max-height:100%;padding:6px;display:flex}.kb-column.drop-here{box-shadow:inset 0 0 0 2px var(--accent)}.kb-col-head{align-items:center;gap:6px;padding:4px 6px 8px;display:flex;position:relative}.kb-col-name{cursor:default;white-space:nowrap;text-overflow:ellipsis;flex:1;margin:0;font-size:14px;font-weight:600;overflow:hidden}.kb-done-mark{color:var(--ok);margin-left:6px;font-size:12px}.kb-col-input{border:1px solid var(--accent);background:var(--bg);border-radius:4px;flex:1;padding:1px 4px;font-weight:600}.kb-count{color:var(--fg-muted);background:var(--bg-active);border-radius:10px;padding:0 7px;font-size:12px}.kb-count.over{background:var(--danger);color:#fff}.kb-icon{cursor:pointer;color:var(--fg-muted);background:0 0;border:0;border-radius:4px;padding:0 4px;font-size:14px}.kb-icon:hover{background:var(--bg-hover);color:var(--fg)}.kb-menu{z-index:20;background:var(--bg);border:1px solid var(--border);border-radius:var(--radius);box-shadow:var(--shadow);flex-direction:column;min-width:210px;padding:4px;display:flex;position:absolute;top:30px;right:4px}.kb-menu button{text-align:left;cursor:pointer;background:0 0;border:0;border-radius:4px;padding:6px 8px;font-size:13px}.kb-menu button:hover{background:var(--bg-hover)}.kb-menu .danger,.kb-drawer-head .danger{color:var(--danger)}.kb-menu-row{justify-content:space-between;align-items:center;gap:8px;padding:4px 8px;font-size:13px;display:flex}.kb-menu-row input{border:1px solid var(--border);background:var(--bg);border-radius:4px;width:64px;padding:2px 4px}.kb-cards{flex-direction:column;gap:6px;min-height:32px;padding:1px;display:flex;overflow-y:auto}.kb-card{background:var(--bg);border:1px solid var(--border);border-radius:var(--radius-sm);cursor:pointer;transition:box-shadow var(--speed);-webkit-user-select:none;user-select:none;padding:8px 10px;box-shadow:0 1px 2px #0f0f0f0d}.kb-card:hover{box-shadow:0 2px 8px #0f0f0f1a}.kb-card:focus-visible{outline:2px solid var(--accent)}.kb-card.dragging{opacity:.4}.kb-card.selected{border-color:var(--accent);background:var(--bg-selected)}.kb-card.done .kb-card-title{color:var(--fg-muted)}.kb-card-title{word-break:break-word;font-size:14px;line-height:1.35}.kb-card-meta{color:var(--fg-muted);flex-wrap:wrap;align-items:center;gap:8px;margin-top:6px;font-size:12px;display:flex}.kb-id{font-family:var(--mono);color:var(--fg-faint);font-size:11px}.kb-prio{font-weight:700}.kb-prio.p-urgent{color:var(--danger)}.kb-prio.p-high{color:#d9730d}.kb-due.overdue,td.overdue{color:var(--danger);font-weight:600}.kb-due.due-today,td.due-today{color:#d9730d;font-weight:600}.kb-check.all{color:var(--ok)}.kb-avatars{margin-left:auto;display:inline-flex}.kb-avatar{color:#fff;border-radius:50%;flex:none;place-items:center;width:20px;height:20px;font-size:9px;font-weight:700;display:inline-grid}.kb-avatars .kb-avatar+.kb-avatar{box-shadow:0 0 0 2px var(--bg);margin-left:-5px}.kb-drop-line{background:var(--accent);border-radius:2px;height:3px;margin:-2px 0}.kb-add{text-align:left;color:var(--fg-muted);cursor:pointer;background:0 0;border:0;border-radius:4px;padding:6px 8px;font-size:13px}.kb-add:hover{background:var(--bg-hover);color:var(--fg)}.kb-add-input{resize:none;border:1px solid var(--accent);border-radius:var(--radius-sm);background:var(--bg);width:100%;padding:6px 8px}.kb-new-col{background:0 0}.kb-add-col{border:1px dashed var(--border);border-radius:var(--radius);background:0 0;width:100%;padding:8px 10px}.kb-labels{flex-wrap:wrap;gap:4px;margin-bottom:5px;display:flex}.kb-label{cursor:default;border:0;border-radius:4px;padding:1px 7px;font-size:11px;font-weight:600}button.kb-label{cursor:pointer}.kb-label.off{opacity:.35}.c-gray{color:#32302c;background:#e3e2e0}.c-red{color:#5d1715;background:#ffe2dd}.c-orange{color:#49290e;background:#fadec9}.c-yellow{color:#402c1b;background:#fdecc8}.c-green{color:#1c3829;background:#dbeddb}.c-teal{color:#10403a;background:#d3eeea}.c-blue{color:#183347;background:#d3e5ef}.c-purple{color:#412454;background:#e8deee}.c-pink{color:#4c2337;background:#f5e0e9}.kb-table{border-collapse:collapse;width:calc(100% - 32px);margin:12px 16px;font-size:13px}.kb-table th{text-align:left;color:var(--fg-muted);border-bottom:1px solid var(--border);cursor:pointer;white-space:nowrap;padding:6px 8px;font-weight:600}.kb-table th.sorted{color:var(--fg)}.kb-table td{border-bottom:1px solid var(--border);padding:6px 8px}.kb-table tbody tr{cursor:pointer}.kb-table tbody tr:hover{background:var(--bg-hover)}.kb-archive{border-top:1px solid var(--border);max-height:30%;padding:10px 16px;overflow:auto}.kb-archive h3{margin:0 0 6px;font-size:14px}.kb-archived{align-items:center;gap:8px;padding:3px 0;font-size:13px;display:flex}.kb-scrim{z-index:30;background:#0f0f0f26;position:absolute;inset:0}.kb-drawer{background:var(--bg);width:min(560px,100%);box-shadow:var(--shadow);z-index:31;padding:12px 24px 40px;position:absolute;top:0;bottom:0;right:0;overflow-y:auto}.kb-drawer-head{align-items:center;gap:6px;display:flex}.kb-grow{flex:1}.kb-tag{background:var(--bg-active);color:var(--fg-muted);border-radius:4px;padding:1px 6px;font-size:11px}.kb-drawer-title{resize:none;field-sizing:content;background:0 0;border:0;width:100%;margin:10px 0 6px;padding:2px 0;font-size:22px;font-weight:700}.kb-drawer-title:focus{outline:none}.kb-props{grid-template-columns:96px 1fr;align-items:center;gap:8px 12px;font-size:13px;display:grid}.kb-props>label{color:var(--fg-muted)}.kb-props select,.kb-props input[type=date]{border:1px solid var(--border);border-radius:var(--radius-sm);background:var(--bg);justify-self:start;padding:3px 6px}.kb-due-row{align-items:center;gap:8px;display:inline-flex}.kb-chips{flex-wrap:wrap;align-items:center;gap:4px;display:flex}.kb-chip{border:1px solid var(--border);background:var(--bg);cursor:pointer;opacity:.55;border-radius:12px;align-items:center;gap:5px;padding:1px 8px 1px 2px;font-size:12px;display:inline-flex}.kb-chip.on{opacity:1;border-color:var(--accent);background:var(--bg-selected)}.kb-new-label{gap:4px;display:inline-flex}.kb-new-label input,.kb-new-label select{border:1px solid var(--border);background:var(--bg);border-radius:4px;padding:1px 4px;font-size:12px}.kb-section{margin-top:22px}.kb-section h4{color:var(--fg-muted);text-transform:uppercase;letter-spacing:.03em;align-items:center;gap:8px;margin:0 0 8px;font-size:13px;display:flex}.kb-desc,.kb-comment-input{border:1px solid var(--border);border-radius:var(--radius-sm);background:var(--bg);resize:vertical;width:100%;padding:8px;font-size:14px}.kb-md{font-size:14px;line-height:1.55}.kb-md>:first-child{margin-top:0}.kb-md>:last-child{margin-bottom:0}.kb-progress{background:var(--bg-active);border-radius:2px;height:4px;margin-bottom:8px;overflow:hidden}.kb-progress div{background:var(--ok);height:100%;transition:width var(--speed)}.kb-check-row{align-items:center;gap:6px;display:flex}.kb-check-text{background:0 0;border:0;flex:1;padding:3px 2px;font-size:14px}.kb-check-text.done{color:var(--fg-muted);text-decoration:line-through}.kb-check-add{color:var(--fg-muted);background:0 0;border:0;width:100%;padding:4px 2px;font-size:14px}.kb-link-row{align-items:center;gap:8px;padding:2px 0;font-size:13px;display:flex}.kb-comment{border-left:2px solid var(--border);margin-bottom:10px;padding:2px 10px}.kb-comment-head{margin-bottom:2px;font-size:12px}.kb-activity{color:var(--fg-muted);margin:0;padding:0;font-size:12px;list-style:none}.kb-activity li{padding:2px 0}.kb-add-row{align-items:center;gap:4px;display:flex}.kb-add-row .kb-add{flex:1}.kb-template-pick{color:var(--fg-muted);cursor:pointer;background:0 0;border:0;max-width:110px;font-size:12px}.kb-template-name{border:1px solid var(--accent);border-radius:var(--radius-sm);background:var(--bg);width:170px;padding:2px 6px;font-size:13px}");
var it = {
	id: "kanban",
	apps: { "kanban.board": nt }
};
export { it as default };
