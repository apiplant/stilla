import { For as e, Show as t, createMemo as n, createSignal as r, onCleanup as i } from "solid-js";
import { claimElement as a, className as o, createComponent as s, delegateEvents as c, effect as l, insert as u, memo as d, readShallow as f, ref as p, setAttribute as m, setProperty as h, setStyleProperty as g, template as _ } from "@solidjs/web";
// ../shared/live.ts
function v(e, t, n, a, o) {
	let [s, c] = r(), [l, u] = r(""), [d, f] = r(!1), p = "", m = 0, h = (e) => `/p/${t}/${e}?path=${encodeURIComponent(a())}`, g = (e) => {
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
		path: a(),
		onReset: () => void x(!0)
	});
	return i(() => {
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
function y(e) {
	let t = 0;
	for (let n of e) t = (t * 31 + n.charCodeAt(0)) % 360;
	return t;
}
var b = () => (/* @__PURE__ */ new Date()).toISOString().slice(0, 10);
function x(e, t = !1) {
	if (!e || t) return "";
	let n = b();
	return e < n ? "overdue" : e === n ? "due-today" : "";
}
function S(e) {
	let t = /* @__PURE__ */ new Date(e + "T00:00:00");
	if (Number.isNaN(t.getTime())) return e;
	let n = /* @__PURE__ */ new Date(b() + "T00:00:00"), r = Math.round((t.getTime() - n.getTime()) / 864e5);
	return r === 0 ? "Today" : r === 1 ? "Tomorrow" : r === -1 ? "Yesterday" : t.toLocaleDateString(void 0, {
		day: "numeric",
		month: "short",
		year: t.getFullYear() === n.getFullYear() ? void 0 : "numeric"
	});
}
function C(e, t) {
	if (document.getElementById(e)) return;
	let n = document.createElement("style");
	n.id = e, n.textContent = t, document.head.append(n);
}
var w = (e) => "/f" + e.split("/").map(encodeURIComponent).join("/"), T = (e, t) => e.navigate(w(t));
async function E(e, t) {
	let n = /^stilla:\/\/f\/([0-9a-f-]{36})(.*)$/.exec(t);
	if (n) {
		let t = await e.fetch(`/api/fs/resolve?id=${n[1]}`);
		if (t.ok) {
			let n = await t.json();
			if (n.path) return T(e, n.path);
		}
	} else {
		if (t.startsWith("/")) return T(e, t.split("#")[0]);
		window.open(t, "_blank", "noopener");
	}
}
// src/TodoApp.tsx
var ee = /* @__PURE__ */ _("<label title=\"Due date\">📅 <input type=date>"), te = /* @__PURE__ */ _("<span>!"), ne = /* @__PURE__ */ _("<label class=td-act title=\"Set a due date\">📅<input type=date>"), re = /* @__PURE__ */ _("<div class=td-task><span class=td-grip draggable=true title=\"Drag to reorder\">⋮⋮</span><input type=checkbox class=td-check><div class=td-body><input class=td-text><div class=td-tokens><!><!><!><!></div></div><div class=td-actions><select class=\"td-act td-prio-select\"title=Priority><option value>–</option><option value=high>!high</option><option value=med>!med</option><option value=low>!low</option></select><button type=button class=td-act title=\"Add a subtask\">↳</button><button type=button class=td-act title=Delete>✕"), ie = /* @__PURE__ */ _("<button type=button class=td-tag>#"), ae = /* @__PURE__ */ _("<span class=td-person>@"), D = /* @__PURE__ */ _("<button type=button class=on title=\"Clear the tag filter\">#<!> ✕"), O = /* @__PURE__ */ _("<select title=Section>"), k = /* @__PURE__ */ _("<p class=td-error>"), A = /* @__PURE__ */ _("<p class=td-muted>No tasks yet. Type one above and press Enter."), oe = /* @__PURE__ */ _("<button type=button class=td-link>Clear <!> done"), se = /* @__PURE__ */ _("<div class=td-foot><input class=td-new-section placeholder=\"+ New section\">"), ce = /* @__PURE__ */ _("<div class=td-app><div class=td-head><div class=td-filters><!><span class=td-sync></span></div><form class=td-quick><input name=q class=td-quick-input placeholder=\"Add a task — try &quot;Call Ana tomorrow #work !high&quot;\"autocomplete=off><button type=submit>Add</button></form></div><div class=td-list><!><!>"), le = /* @__PURE__ */ _("<input class=td-title aria-label=\"List title\">"), ue = /* @__PURE__ */ _("<button type=button>"), de = /* @__PURE__ */ _("<option>"), fe = /* @__PURE__ */ _("<p class=td-muted>Loading…"), pe = /* @__PURE__ */ _("<label class=td-mine><input type=checkbox>Only tasks for @"), me = /* @__PURE__ */ _("<p class=td-muted>Nothing open anywhere. 🎉"), he = /* @__PURE__ */ _("<input type=checkbox class=td-check aria-label=\"Mark as done\">"), ge = /* @__PURE__ */ _("<span>📅 "), _e = /* @__PURE__ */ _("<div class=\"td-task td-agenda-row\"><span class=td-agenda-title></span><a href=# class=td-from>"), ve = /* @__PURE__ */ _("<span class=td-check-ro title=\"In a document: open it to tick\">☐"), ye = /* @__PURE__ */ _("<p class=td-muted>Nothing here."), be = /* @__PURE__ */ _("<div class=td-section><input class=td-section-name><button type=button class=\"td-act td-add-here\">+"), xe = /* @__PURE__ */ _("<p class=td-note>"), j = (e, t = !0) => requestAnimationFrame(() => {
	let n = document.querySelector(`.td-text[data-id="${e}"]`);
	n && (n.focus(), t && n.setSelectionRange(n.value.length, n.value.length));
});
function M(i) {
	let c = v(i.sdk, "todo", "list", () => i.path), [_, C] = r("all"), [w, T] = r(""), [M, N] = r(""), [P, F] = r(), [I, L] = r(), [Ce, we] = r(), [R, Te] = r(!1), [z, Ee] = r("");
	i.sdk.client.me().then((e) => Ee(e.email.split("@")[0] ?? "")).catch(() => {});
	let B = async (e) => {
		try {
			return await c.op(e);
		} catch (e) {
			return T(e instanceof Error ? e.message : String(e)), setTimeout(() => T(""), 4e3), [];
		}
	}, V = n(() => (c.data()?.items ?? []).filter((e) => e.kind === "task")), H = n(() => (c.data()?.items ?? []).filter((e) => e.kind === "section").map((e) => e.name)), De = (e) => {
		let t = _();
		return t === "done" ? e.done : t === "today" ? !e.done && !!e.due && e.due <= b() : t !== "upcoming" || !e.done && !!e.due && e.due > b();
	}, U = () => _() !== "all", W = n(() => {
		let e = V();
		return {
			open: e.filter((e) => !e.done).length,
			done: e.filter((e) => e.done).length,
			today: e.filter((e) => !e.done && e.due && e.due <= b()).length
		};
	}), Oe = async () => {
		let e = await i.sdk.fetch("/p/todo/agenda");
		e.ok && we((await e.json()).tasks);
	}, ke = async (e) => {
		await B({
			op: "add",
			text: e,
			section: M() || (H()[0] ?? null)
		});
	}, Ae = async (e, t, n) => {
		let r = V(), i = r.findIndex((e) => e.id === t.id);
		if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) e.preventDefault(), await G(t, n.value), B({
			op: "toggle",
			id: t.id,
			done: !t.done
		});
		else if (e.key === "Enter") {
			e.preventDefault(), await G(t, n.value);
			let r = (await B({
				op: "add",
				text: "",
				after: t.id
			}))[0]?.task;
			r && requestAnimationFrame(() => {
				let e = document.querySelector(`.td-text[data-id="${r}"]`);
				e?.focus(), e?.select();
			});
		} else if (e.key === "Tab") e.preventDefault(), await G(t, n.value), await B({
			op: "indent",
			id: t.id,
			delta: e.shiftKey ? -1 : 1
		}), j(t.id);
		else if (e.key === "Backspace" && n.value === "") {
			e.preventDefault();
			let n = r[i - 1];
			await B({
				op: "delete",
				id: t.id
			}), n && j(n.id);
		} else if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
			e.preventDefault(), await G(t, n.value);
			let i = r.filter((e) => e.depth === t.depth), a = i.findIndex((e) => e.id === t.id);
			if (e.key === "ArrowUp" && a > 0 && await B({
				op: "move",
				id: t.id,
				before: i[a - 1].id
			}), e.key === "ArrowDown" && a < i.length - 1) {
				let e = i[a + 2];
				await B(e ? {
					op: "move",
					id: t.id,
					before: e.id
				} : {
					op: "move",
					id: t.id,
					section: je(t.id)
				});
			}
			j(t.id);
		} else e.key === "ArrowUp" && i > 0 && (e.preventDefault(), j(r[i - 1].id)), e.key === "ArrowDown" && i < r.length - 1 && (e.preventDefault(), j(r[i + 1].id)), e.key === "Escape" && n.blur();
	}, je = (e) => {
		let t = null;
		for (let n of c.data()?.items ?? []) if (n.kind === "section" && (t = n.name), n.kind === "task" && n.id === e) return t;
		return null;
	}, G = async (e, t) => {
		let n = t.trim();
		n !== e.raw && n && await B({
			op: "edit",
			id: e.id,
			text: n
		});
	}, Me = (n) => {
		let r = () => n.t, i;
		var a = re(), c = a.firstChild, d = c.nextSibling, _ = d.nextSibling, v = _.firstChild, b = v.nextSibling, C = b.firstChild, w = C.nextSibling, T = w.nextSibling, E = T.nextSibling, D = _.nextSibling, O = D.firstChild, k = O.nextSibling, A = k.nextSibling;
		return a.addEventListener("drop", (e) => {
			e.preventDefault();
			let t = P();
			F(void 0), L(void 0), t && t !== r().id && B({
				op: "move",
				id: t,
				before: r().id
			});
		}), a.addEventListener("dragleave", () => I() === r().id && L(void 0)), a.addEventListener("dragover", (e) => {
			P() && P() !== r().id && (e.preventDefault(), L(r().id));
		}), c.addEventListener("dragend", () => (F(void 0), L(void 0))), c.addEventListener("dragstart", (e) => {
			e.dataTransfer.setData("text/plain", r().id), F(r().id);
		}), d.addEventListener("change", (e) => void B({
			op: "toggle",
			id: r().id,
			done: e.currentTarget.checked
		})), v.addEventListener("blur", (e) => {
			let t = e.currentTarget.value;
			e.currentTarget.value = r().title, G(r(), t);
		}), v._$$keydown = (e) => void Ae(e, r(), i), v.addEventListener("focus", (e) => e.currentTarget.value = r().raw), p(() => (e) => i = e, v), u(b, s(t, {
			get when() {
				return r().due;
			},
			get children() {
				var e = ee(), t = e.firstChild.nextSibling;
				return u(e, () => S(r().due), t), t.addEventListener("change", (e) => void B({
					op: "set_due",
					id: r().id,
					due: e.currentTarget.value || null
				})), l(() => ({
					e: f(["td-due", x(r().due, r().done)]),
					t: r().due ?? ""
				}), ({ e: n, t: r }, i) => {
					o(e, n, i?.e), t.value = r ?? "";
				}), e;
			}
		}), C), u(b, s(t, {
			get when() {
				return r().priority;
			},
			get children() {
				var e = te();
				return e.firstChild, u(e, () => r().priority, null), l(() => `td-prio p-${r().priority}`, (t, n) => {
					o(e, t, n);
				}), e;
			}
		}), w), u(b, s(e, {
			get each() {
				return r().tags;
			},
			children: (e) => (() => {
				var t = ie();
				return t.firstChild, t._$$click = () => Ne(e), u(t, e, null), l(() => String(y(e)), (e) => {
					g(t, "--h", e);
				}), t;
			})()
		}), T), u(b, s(e, {
			get each() {
				return r().assignees;
			},
			children: (e) => (() => {
				var t = ae();
				return t.firstChild, u(t, e, null), t;
			})()
		}), E), u(D, s(t, {
			get when() {
				return !r().due;
			},
			get children() {
				var e = ne();
				return e.firstChild.nextSibling.addEventListener("change", (e) => void B({
					op: "set_due",
					id: r().id,
					due: e.currentTarget.value || null
				})), e;
			}
		}), O), O.addEventListener("change", (e) => void B({
			op: "set_priority",
			id: r().id,
			priority: e.currentTarget.value || null
		})), k._$$click = async () => {
			let e = (await B({
				op: "add",
				text: "",
				parent: r().id
			}))[0]?.task;
			e && requestAnimationFrame(() => {
				let t = document.querySelector(`.td-text[data-id="${e}"]`);
				t?.focus(), t?.select();
			});
		}, A._$$click = () => void B({
			op: "delete",
			id: r().id
		}), l(() => ({
			e: !!r().done,
			t: I() === r().id,
			a: P() === r().id,
			o: `${(U() ? 0 : r().depth) * 26 + 8}px`,
			i: r().done,
			n: r().done ? "Mark as not done" : "Mark as done",
			s: r().id,
			h: r().title,
			r: r().raw ? "" : "New task",
			d: r().priority ?? ""
		}), ({ e, t, a: n, o: r, i, n: o, s, h: c, r: l, d: u }, f) => {
			e !== f?.e && a.classList.toggle("done", e), t !== f?.t && a.classList.toggle("over", t), n !== f?.a && a.classList.toggle("dragging", n), r !== f?.o && g(a, "padding-left", r), d.checked = i, o !== f?.n && m(d, "aria-label", o), s !== f?.s && m(v, "data-id", s), v.value = c ?? "", l !== f?.r && m(v, "placeholder", l), h(O, "value", u);
		}), a;
	}, [K, Ne] = r(), Pe = (e) => !K() || e.tags.includes(K()), Fe = n(() => V().filter((e) => De(e) && Pe(e)).sort((e, t) => (e.due ?? "9999").localeCompare(t.due ?? "9999")));
	var q = ce(), J = q.firstChild, Y = J.firstChild, Ie = Y.firstChild, X = Ie.nextSibling, Z = Y.nextSibling, Le = Z.firstChild.nextSibling, Q = J.nextSibling, $ = Q.firstChild, Re = $.nextSibling;
	return u(J, s(t, {
		get when() {
			return c.data();
		},
		children: (e) => (() => {
			var t = le();
			return t.addEventListener("change", (e) => void B({
				op: "set_title",
				title: e.currentTarget.value
			})), l(() => e().title || i.meta.name.replace(/\.todo(\.md)?$/i, ""), (e) => {
				t.value = e ?? "";
			}), t;
		})()
	}), Y), u(Y, () => [
		["all", `All · ${W().open}`],
		["today", `Today · ${W().today}`],
		["upcoming", "Upcoming"],
		["done", `Done · ${W().done}`],
		["agenda", "Everywhere"]
	].map(([e, t]) => (() => {
		var n = ue();
		return n._$$click = () => {
			C(e), e === "agenda" && Oe();
		}, u(n, t), l(() => _() === e, (e) => {
			n.classList.toggle("on", e);
		}), n;
	})()), Ie), u(Y, s(t, {
		get when() {
			return K();
		},
		get children() {
			var e = D(), t = e.firstChild.nextSibling;
			return t.nextSibling, e._$$click = () => Ne(void 0), u(e, K, t), e;
		}
	}), X), u(X, () => c.saving() ? "Saving…" : ""), Z.addEventListener("submit", (e) => {
		e.preventDefault();
		let t = e.currentTarget.elements.namedItem("q"), n = t.value.trim();
		n && ke(n), t.value = "";
	}), u(Z, s(t, {
		get when() {
			return H().length > 1;
		},
		get children() {
			var t = O();
			return t.addEventListener("change", (e) => N(e.currentTarget.value)), u(t, s(e, {
				get each() {
					return H();
				},
				children: (e) => (() => {
					var t = de();
					return t.value = e, u(t, e), t;
				})()
			})), l(() => M() || H()[0], (e) => {
				h(t, "value", e);
			}), t;
		}
	}), Le), u(q, s(t, {
		get when() {
			return w() || c.error();
		},
		get children() {
			var e = k();
			return u(e, () => w() || c.error()), e;
		}
	}), Q), u(Q, s(t, {
		get when() {
			return _() === "agenda";
		},
		get children() {
			return s(t, {
				get when() {
					return Ce();
				},
				get fallback() {
					return fe();
				},
				children: (n) => s(t, {
					get when() {
						return n().length;
					},
					get fallback() {
						return me();
					},
					get children() {
						return [(() => {
							var e = pe(), t = e.firstChild;
							return t.nextSibling, t.addEventListener("change", (e) => Te(e.currentTarget.checked)), u(e, () => z() || "me", null), l(() => R(), (e) => {
								t.checked = e;
							}), e;
						})(), s(e, {
							get each() {
								return [...n()].filter((e) => !R() || e.task.assignees.includes(z())).sort((e, t) => (e.task.due ?? "9999").localeCompare(t.task.due ?? "9999"));
							},
							children: (e) => (() => {
								var n = _e(), r = n.firstChild, d = r.nextSibling;
								return u(n, s(t, {
									get when() {
										return e.editable;
									},
									get fallback() {
										return ve();
									},
									get children() {
										var t = he();
										return t.addEventListener("change", async () => {
											await i.sdk.fetch(`/p/todo/op?path=${encodeURIComponent(e.path)}`, {
												method: "POST",
												headers: { "content-type": "application/json" },
												body: JSON.stringify({
													op: "toggle",
													id: e.task.id,
													done: !0
												})
											}), Oe(), e.path === i.path && c.reload();
										}), t;
									}
								}), r), u(r, () => e.task.title || e.task.raw), u(n, s(t, {
									get when() {
										return e.task.due;
									},
									get children() {
										var t = ge();
										return t.firstChild, u(t, () => S(e.task.due), null), l(() => f(["td-due", x(e.task.due)]), (e, n) => {
											o(t, e, n);
										}), t;
									}
								}), d), d._$$click = (t) => (t.preventDefault(), void E(i.sdk, e.path)), a(d), u(d, () => e.list || e.path), n;
							})()
						})];
					}
				})
			});
		}
	}), $), u(Q, s(t, {
		get when() {
			return _() !== "agenda";
		},
		get children() {
			return [s(t, {
				get when() {
					return c.data();
				},
				get fallback() {
					return fe();
				},
				get children() {
					return s(t, {
						get when() {
							return d(() => !U())() && !K();
						},
						get fallback() {
							return s(t, {
								get when() {
									return Fe().length;
								},
								get fallback() {
									return ye();
								},
								get children() {
									return s(e, {
										get each() {
											return Fe();
										},
										children: (e) => s(Me, { t: e })
									});
								}
							});
						},
						get children() {
							return [s(e, {
								get each() {
									return c.data().items;
								},
								children: (e) => e.kind === "section" ? (() => {
									var t = be(), n = t.firstChild, r = n.nextSibling;
									return n.addEventListener("change", (t) => void B({
										op: "rename_section",
										from: e.name,
										to: t.currentTarget.value
									})), r._$$click = async () => {
										let t = (await B({
											op: "add",
											text: "",
											section: e.name
										}))[0]?.task;
										t && requestAnimationFrame(() => {
											let e = document.querySelector(`.td-text[data-id="${t}"]`);
											e?.focus(), e?.select();
										});
									}, l(() => ({
										e: e.name,
										t: `Add a task to ${e.name}`
									}), ({ e, t }, i) => {
										n.value = e ?? "", t !== i?.t && m(r, "title", t);
									}), t;
								})() : e.kind === "task" ? s(Me, { t: e }) : (() => {
									var t = xe();
									return l(() => Se(e.text), (e) => {
										t.innerHTML = e;
									}), t;
								})()
							}), s(t, {
								get when() {
									return !V().length;
								},
								get children() {
									return A();
								}
							})];
						}
					});
				}
			}), (() => {
				var e = se(), n = e.firstChild;
				return n._$$keydown = (e) => {
					e.key === "Enter" && e.currentTarget.value.trim() && (B({
						op: "add_section",
						name: e.currentTarget.value.trim()
					}), e.currentTarget.value = "");
				}, u(e, s(t, {
					get when() {
						return W().done;
					},
					get children() {
						var e = oe(), t = e.firstChild.nextSibling;
						return t.nextSibling, e._$$click = () => void B({ op: "clear_done" }), u(e, () => W().done, t), e;
					}
				}), null), e;
			})()];
		}
	}), Re), l(() => !!c.saving(), (e) => {
		X.classList.toggle("saving", e);
	}), q;
}
function Se(e) {
	return e.replace(/[&<>"]/g, (e) => ({
		"&": "&amp;",
		"<": "&lt;",
		">": "&gt;",
		"\"": "&quot;"
	})[e]);
}
// src/index.tsx
c(["keydown", "click"]), C("stilla-todo-css", ".td-app{max-width:820px;margin:0 auto;padding:24px 24px 80px}.td-title{background:0 0;border:0;width:100%;margin-bottom:10px;padding:0;font-size:28px;font-weight:700}.td-title:focus{outline:none}.td-filters{flex-wrap:wrap;align-items:center;gap:4px;margin-bottom:12px;display:flex}.td-filters button{border:1px solid var(--border);background:var(--bg);cursor:pointer;color:var(--fg-muted);border-radius:14px;padding:2px 11px;font-size:13px}.td-filters button.on{background:var(--fg);color:var(--bg);border-color:var(--fg)}.td-sync{color:var(--accent);margin-left:auto;font-size:12px}.td-quick{gap:6px;margin-bottom:18px;display:flex}.td-quick-input{border:1px solid var(--border);border-radius:var(--radius);background:var(--bg);flex:1;padding:8px 12px;font-size:14px}.td-quick-input:focus{border-color:var(--accent);outline:none}.td-quick select,.td-quick button{border:1px solid var(--border);border-radius:var(--radius);background:var(--bg);cursor:pointer;padding:0 10px}.td-quick button{background:var(--accent);color:var(--accent-fg);border-color:var(--accent)}.td-error{color:var(--danger);font-size:13px}.td-muted{color:var(--fg-muted);padding:8px;font-size:14px}.td-section{border-bottom:1px solid var(--border);align-items:center;gap:6px;margin:22px 0 4px;display:flex}.td-section-name{background:0 0;border:0;flex:1;padding:4px 2px;font-size:15px;font-weight:650}.td-section-name:focus{outline:none}.td-task{border-radius:var(--radius-sm);align-items:flex-start;gap:8px;padding:3px 8px;display:flex;position:relative}.td-task:hover{background:var(--bg-hover)}.td-task.over{box-shadow:inset 0 2px 0 var(--accent)}.td-task.dragging{opacity:.4}.td-grip{cursor:grab;color:var(--fg-faint);letter-spacing:-2px;opacity:0;-webkit-user-select:none;user-select:none;padding-top:5px;font-size:11px}.td-task:hover .td-grip{opacity:1}.td-check{width:16px;height:16px;accent-color:var(--accent);cursor:pointer;flex:none;margin-top:6px}.td-body{flex:1;min-width:0}.td-text{background:0 0;border:0;width:100%;padding:3px 0;font-size:15px}.td-text:focus{outline:none}.td-task.done .td-text{color:var(--fg-muted);text-decoration:line-through}.td-tokens{flex-wrap:wrap;gap:6px;font-size:12px;display:flex}.td-tokens:empty{display:none}.td-due{color:var(--fg-muted);cursor:pointer;position:relative}.td-due input[type=date],.td-act input[type=date]{opacity:0;cursor:pointer;width:100%;position:absolute;inset:0}.td-due.overdue{color:var(--danger);font-weight:600}.td-due.due-today{color:#d9730d;font-weight:600}.td-prio{font-weight:600}.td-prio.p-high{color:var(--danger)}.td-prio.p-med{color:#d9730d}.td-prio.p-low{color:var(--fg-muted)}.td-tag{cursor:pointer;background:hsl(var(--h) 60% 92%);color:hsl(var(--h) 45% 30%);border:0;border-radius:4px;padding:0 6px;font-size:12px}.td-person{color:var(--accent)}.td-actions{opacity:0;transition:opacity var(--speed);gap:2px;display:flex}.td-task:hover .td-actions,.td-task:focus-within .td-actions{opacity:1}.td-act{cursor:pointer;color:var(--fg-muted);background:0 0;border:0;border-radius:4px;padding:2px 6px;font-size:13px;position:relative}.td-act:hover{background:var(--bg-active);color:var(--fg)}.td-prio-select{appearance:none}.td-note{color:var(--fg-muted);margin:6px 8px;font-size:14px}.td-foot{align-items:center;gap:10px;margin-top:18px;display:flex}.td-new-section{border:0;border-bottom:1px dashed var(--border);background:0 0;flex:1;padding:6px 2px}.td-link{color:var(--accent);cursor:pointer;background:0 0;border:0;font-size:13px}.td-agenda-row{align-items:center;padding:6px 8px}.td-agenda-title{flex:1}.td-from{color:var(--fg-muted);font-size:12px}.td-mine{color:var(--fg-muted);align-items:center;gap:6px;margin:0 8px 8px;font-size:13px;display:flex}.td-check-ro{color:var(--fg-faint);text-align:center;width:16px}");
var N = {
	id: "todo",
	apps: { "todo.list": M }
};
export { N as default };
