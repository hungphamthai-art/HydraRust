/** Where things are, in dots of the window. Steam's browser (Chrome 126) tells
 * the place of what is inside a `zoom` in that zoom's own dots; from Chrome
 * 128 on it is the window's. Asked once, by looking. */
let own: boolean | undefined;
function inZoomsDots(page: Document): boolean {
  if (own !== undefined) return own;
  const outer = page.createElement("div");
  const inner = page.createElement("div");
  outer.style.cssText = "position:fixed;left:0;top:0;zoom:.5;visibility:hidden;pointer-events:none";
  inner.style.cssText = "width:100px;height:1px";
  outer.appendChild(inner);
  page.body?.appendChild(outer);
  const width = inner.getBoundingClientRect().width;
  outer.remove();
  if (!width) return false;
  return (own = width > 75);
}
/** How much larger than its own dots something is drawn. */
export function zoomOf(one: Element): number {
  const view = one.ownerDocument.defaultView;
  let all = 1;
  for (let at: Element | null = one; at && view; at = at.parentElement) all *= parseFloat((view.getComputedStyle(at) as any).zoom) || 1;
  return all;
}
export interface Place {
  left: number;
  top: number;
  right: number;
  bottom: number;
  width: number;
  height: number;
}
export function rectOf(one: Element): Place {
  const box = one.getBoundingClientRect();
  const by = inZoomsDots(one.ownerDocument) ? zoomOf(one) : 1;
  return { left: box.left * by, top: box.top * by, right: box.right * by, bottom: box.bottom * by, width: box.width * by, height: box.height * by };
}
