// Draw a piece of a page again from its HTML, touching only what changed.
// What stays keeps its element, so the keyboard's focus, a half-typed name and
// a canvas's picture survive, and a click never lands on a row that was just
// replaced.

/** Make `el`'s inside look like `html` */
export function paint(el, html) {
  if (el.painted === html) return;
  el.painted = html;
  const t = document.createElement("template");
  t.innerHTML = html;
  children(el, t.content);
}

function children(old, now) {
  const next = [...now.childNodes];
  next.forEach((n, i) => {
    const o = old.childNodes[i];
    if (!o) old.append(n);
    else if (o.nodeType !== n.nodeType || o.nodeName !== n.nodeName || o.dataset?.key !== n.dataset?.key) o.replaceWith(n);
    else if (n.nodeType === 1) element(o, n);
    else if (o.data !== n.data) o.data = n.data;
  });
  while (old.childNodes.length > next.length) old.lastChild.remove();
}

function element(o, n) {
  for (const a of [...o.attributes]) if (!n.hasAttribute(a.name)) o.removeAttribute(a.name);
  for (const a of n.attributes) if (o.getAttribute(a.name) !== a.value) o.setAttribute(a.name, a.value);
  if (o.nodeName === "INPUT") {
    // (what's being typed is left alone)
    if (o.type === "checkbox") o.checked = n.hasAttribute("checked");
    else if (o !== document.activeElement) o.value = n.getAttribute("value") ?? "";
  }
  children(o, n);
}
