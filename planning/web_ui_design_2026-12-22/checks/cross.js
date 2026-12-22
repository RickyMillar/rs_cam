/* Runs in the page. It lists each chart label that touches a line of its chart.
   A label may touch the thin grid, because the label has a halo there. */
(() => {
  const out = [];
  for (const svg of document.querySelectorAll('svg.cv')) {
    if (!svg.getBoundingClientRect().width) continue;
    const lines = [...svg.querySelectorAll('path.lim,path.iso,path.der,path.cont,path.lead2,path.e-path')].filter((p) => p.getTotalLength() > 0);
    for (const t of svg.querySelectorAll('text.ln')) {
      if (!t.textContent.trim() || t.getAttribute('transform')) continue;
      const b = t.getBBox(), x0 = b.x + 1, x1 = b.x + b.width - 1, y0 = b.y + 2.5, y1 = b.y + b.height - 1; // the glyphs, without the empty edge of the line box
      for (const p of lines) {
        const n = p.getTotalLength(), h = (parseFloat(getComputedStyle(p).strokeWidth) || 1) / 2; let hit = false;
        for (let s = 0; s <= n && !hit; s += 1.5) { const q = p.getPointAtLength(s); hit = q.x > x0 - h && q.x < x1 + h && q.y > y0 - h && q.y < y1 + h; }
        if (hit) { out.push(`${svg.getAttribute('aria-label').slice(0, 24)}: ${t.textContent} x ${p.getAttribute('class')}`); break; }
      }
    }
  }
  return out;
})()
