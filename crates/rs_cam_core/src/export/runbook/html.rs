//! The run book page: one self-contained HTML file. The images are PNG
//! data URIs inside SVG elements, with the labels as SVG text over them.
//! Light and dark themes; one reading column for a phone at the machine.

use std::fmt::Write;

use super::svg::esc;
use super::{Figure, RunBookData, SplitFile, ToolSegment, ToolStart};
use crate::session::CycleTime;

/// Standard base64 (RFC 4648, with padding).
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let sym = |v: u32| char::from(ALPHABET.get((v & 63) as usize).copied().unwrap_or(b'A'));
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk.first().copied().unwrap_or(0));
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(sym(n >> 18));
        out.push(sym(n >> 12));
        out.push(if chunk.len() > 1 { sym(n >> 6) } else { '=' });
        out.push(if chunk.len() > 2 { sym(n) } else { '=' });
    }
    out
}

/// A duration as the operator reads it: `2 h 51 min`, `31 min`, `25 s`.
#[must_use]
pub fn duration(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "-".to_owned();
    }
    let s = seconds.round() as u64;
    if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        format!("{} min", (s + 30) / 60)
    } else {
        let m = (s + 30) / 60;
        format!("{} h {} min", m / 60, m % 60)
    }
}

/// A cycle time with no basis is a dash, not zero.
fn time(t: &CycleTime) -> String {
    match t.basis {
        Some(_) => duration(t.seconds),
        None => "-".to_owned(),
    }
}

fn figure(out: &mut String, fig: &Figure) {
    let _ = write!(
        out,
        r#"<figure class="fig"><svg class="render" viewBox="0 0 {w} {h}" role="img" aria-label="{cap}"><image width="{w}" height="{h}" href="data:image/png;base64,{data}"/>"#,
        w = fig.width,
        h = fig.height,
        cap = esc(&fig.caption),
        data = base64(&fig.png),
    );
    for label in &fig.labels {
        // The zero label sits under and to the right of the zero point, so
        // it does not cover the triad. An axis label is centred on its point
        // (core puts it past the arm tip). A part label sits above its point.
        let (dx, dy, anchor) = match label.kind {
            super::LabelKind::Zero => (14.0, 34.0, "start"),
            super::LabelKind::AxisX | super::LabelKind::AxisY | super::LabelKind::AxisZ => {
                (0.0, 7.0, "middle")
            }
            super::LabelKind::Part | super::LabelKind::Note => (0.0, -10.0, "middle"),
        };
        let _ = write!(
            out,
            r#"<text class="{}" x="{:.1}" y="{:.1}" text-anchor="{anchor}">{}</text>"#,
            label.kind.class(),
            label.x + dx,
            label.y + dy,
            esc(&label.text)
        );
    }
    let _ = write!(
        out,
        "</svg><figcaption>{}</figcaption></figure>",
        esc(&fig.caption)
    );
}

const STYLE: &str = r#"
:root{
 --bg:#f2f3f1; --panel:#ffffff; --fg:#1c2220; --muted:#5b6662; --line:#d6dbd8;
 --accent:#2f6f8f; --accent-soft:#e1edf3; --warn:#9a520e; --warn-soft:#fbeedf; --ok:#2d7849; --ok-soft:#e2f1e7;
 --tool:#3b4652; --toolfill:#c9d3dc; --flute:#8aa0b4; --stockfill:#ecd7b4; --stockline:#7a5426;
 --sans:system-ui,-apple-system,"Segoe UI",sans-serif;
 --mono:ui-monospace,Menlo,Consolas,monospace;
}
@media (prefers-color-scheme:dark){:root:not([data-theme="light"]){
 --bg:#141918; --panel:#1c2321; --fg:#e3e8e5; --muted:#99a5a0; --line:#323e3a;
 --accent:#7cb8d6; --accent-soft:#1e3440; --warn:#e6a35e; --warn-soft:#3a2a16; --ok:#7ccf9c; --ok-soft:#1a3226;
 --tool:#c9d3dc; --toolfill:#3b4652; --flute:#5d7286; --stockfill:#4f3d27; --stockline:#c9a46c; color-scheme:dark}}
:root[data-theme="dark"]{
 --bg:#141918; --panel:#1c2321; --fg:#e3e8e5; --muted:#99a5a0; --line:#323e3a;
 --accent:#7cb8d6; --accent-soft:#1e3440; --warn:#e6a35e; --warn-soft:#3a2a16; --ok:#7ccf9c; --ok-soft:#1a3226;
 --tool:#c9d3dc; --toolfill:#3b4652; --flute:#5d7286; --stockfill:#4f3d27; --stockline:#c9a46c; color-scheme:dark}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font-family:var(--sans);font-size:15px;line-height:1.5}
.wrap{max-width:900px;margin:0 auto;padding:24px 16px 64px;display:flex;flex-direction:column;gap:20px}
h1{font-size:1.6rem;margin:0;font-weight:600}
h2{font-size:1.2rem;margin:0;font-weight:600}
h3{font-size:1.02rem;margin:0;font-weight:600}
p{margin:0}
.muted{color:var(--muted)}
.mono{font-family:var(--mono);font-size:.9em}
.panel{background:var(--panel);border:1px solid var(--line);border-radius:6px;padding:16px;display:grid;gap:12px;min-width:0}
.caution{background:var(--warn-soft);border-left:4px solid var(--warn);padding:10px 14px;border-radius:4px}
.caution b{color:var(--warn)}
.toolcard p{margin:8px 0}
.toolcard p.check{font-weight:600}
.zero{background:var(--accent-soft);border-left:4px solid var(--accent);padding:10px 14px;border-radius:4px}
.tbl{overflow-x:auto}
table{border-collapse:collapse;width:100%;font-variant-numeric:tabular-nums}
th{font-size:.72rem;letter-spacing:.05em;text-transform:uppercase;color:var(--muted);text-align:left;font-weight:600;padding:6px 8px;border-bottom:1px solid var(--line)}
td{padding:6px 8px;border-bottom:1px solid var(--line);vertical-align:top}
tr:last-child td{border-bottom:0}
.t{font-family:var(--mono);font-weight:600;background:var(--accent-soft);color:var(--accent);padding:1px 7px;border-radius:4px;white-space:nowrap}
.chips{display:flex;flex-wrap:wrap;gap:6px 10px;align-items:baseline}
.chip{font-family:var(--mono);font-size:.78rem;border:1px solid var(--line);border-radius:99px;padding:1px 9px;color:var(--muted)}
ul{margin:0;padding-left:20px}
.fig{margin:0;display:grid;gap:6px}
.fig svg.render{width:100%;height:auto;border-radius:4px;border:1px solid var(--line);background:#f7f7f5}
.fig figcaption{font-size:.82rem;color:var(--muted)}
.render text{font-family:var(--sans);font-weight:700;font-size:22px;paint-order:stroke;stroke:#fff;stroke-width:6px;stroke-linejoin:round}
.render .lx{fill:#c01a14}.render .ly{fill:#13801f}.render .lz{fill:#1d44c8}.render .l0{fill:#111;font-size:21px}
.render .lp{fill:#8a3c00;font-size:16px}.render .ln{fill:#222;font-size:15px}
.facts td:nth-child(2){white-space:nowrap}
.topview{width:100%;height:auto;max-height:520px;border:1px solid var(--line);border-radius:4px;background:var(--panel)}
.topview .stock{fill:var(--stockfill);stroke:var(--stockline)}
.topview .clamp{fill:#f08a20;fill-opacity:.85;stroke:#8a3c00}
.topview .pin{fill:#333;stroke:#fff}
.topview text{font-family:var(--sans);fill:var(--fg)}
.topview .dims line{stroke:var(--muted)}
.topview .triad line{stroke-linecap:round}.topview .ax{stroke:#c01a14}.topview .ay{stroke:#13801f}
.topview .tx{fill:#c01a14;font-weight:700}.topview .ty{fill:#13801f;font-weight:700}.topview .t0{font-weight:700}
.topview .zero{fill:#fff;stroke:#111}
.tool{display:block;width:100%;max-width:360px;max-height:340px;height:auto;margin:0 auto}
.tool .body{fill:var(--toolfill);stroke:var(--tool);stroke-width:1.5}
.tool .collet{fill:none;stroke:var(--muted);stroke-dasharray:4 3}
.tool .flutetop{stroke:var(--flute);stroke-width:1;stroke-dasharray:3 3}
.tool .dim{stroke:var(--muted);stroke-width:1}
.tool .dimt{fill:var(--fg);font-family:var(--sans);font-size:13px}
.toolcard{display:grid;grid-template-columns:minmax(0,3fr) minmax(0,2fr);gap:12px;align-items:start}
.toolcard>div{min-width:0}
@media (max-width:640px){.toolcard{grid-template-columns:1fr}}
ol.steps{list-style:none;margin:0;padding:0;display:grid;gap:10px}
ol.steps>li{display:grid;grid-template-columns:auto minmax(0,1fr);gap:10px;align-items:start;padding:10px 8px;border-radius:6px;border:1px solid var(--line)}
ol.steps>li.done{background:var(--ok-soft)}
ol.steps input{width:22px;height:22px;margin-top:3px;accent-color:var(--ok)}
.what{display:grid;gap:10px;min-width:0}
.tot{font-family:var(--mono);font-size:1.05rem}
button{font:inherit;padding:6px 12px;border:1px solid var(--line);border-radius:4px;background:var(--panel);color:var(--fg);cursor:pointer}
"#;

/// The page of `data`.
pub(super) fn page(data: &RunBookData, split_files: &[SplitFile]) -> String {
    let mut o = String::with_capacity(1 << 20);
    let job = &data.job;
    let _ = write!(
        o,
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>{} run book</title><style>{STYLE}</style></head><body><main class="wrap">"#,
        esc(&job.name)
    );
    let _ = write!(
        o,
        r#"<header class="panel"><h1>{} run book</h1><p>{}, stock {:.1} x {:.1} x {:.1} mm. Machine: {}. Post: {}.</p><p class="muted">Written by the export on {}. Build: <span class="mono">{}</span>. Tick each step as you go; the ticks stay in this browser only.</p><div><button type="button" id="clear">Clear all ticks</button></div></header>"#,
        esc(&job.name),
        esc(&job.material),
        job.stock_mm[0],
        job.stock_mm[1],
        job.stock_mm[2],
        esc(&job.machine),
        esc(&job.post),
        esc(&job.date),
        esc(&job.build),
    );

    files_panel(&mut o, data, split_files);
    tools_panel(&mut o, data);
    safety_panel(&mut o, data);
    for (si, setup) in data.setups.iter().enumerate() {
        setup_panel(&mut o, data, si);
        let _ = setup;
    }
    warnings_panel(&mut o, data);

    let key = format!(
        "rs_cam-runbook:{}:{}:{}",
        job.name, data.program_file, job.date
    );
    let _ = write!(
        o,
        r#"</main><script>
(function(){{
const KEY={key};
let st={{}};
try{{ st=JSON.parse(localStorage.getItem(KEY)||"{{}}")||{{}}; }}catch(e){{ st={{}}; }}
function save(){{ try{{ localStorage.setItem(KEY, JSON.stringify(st)); }}catch(e){{}} }}
document.querySelectorAll('ol.steps input[type=checkbox]').forEach(function(box){{
  const li=box.closest('li'); const id=box.dataset.id;
  box.checked=!!st[id]; li.classList.toggle('done', box.checked);
  box.addEventListener('change', function(){{ st[id]=box.checked; li.classList.toggle('done', box.checked); save(); }});
}});
const clear=document.getElementById('clear');
if(clear) clear.addEventListener('click', function(){{ st={{}}; save(); document.querySelectorAll('ol.steps input').forEach(function(b){{ b.checked=false; b.closest('li').classList.remove('done'); }}); }});
}})();
</script></body></html>"#,
        key = json_string(&key)
    );
    o
}

/// A JSON string literal (for the script).
fn json_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"rs_cam-runbook\"".to_owned())
}

fn files_panel(o: &mut String, data: &RunBookData, split_files: &[SplitFile]) {
    let _ = write!(
        o,
        r#"<section class="panel"><h2>Files</h2><div class="tbl"><table><tr><th>Cut file</th><th>Time</th><th>Tool order</th></tr><tr><td class="mono">{}</td><td>{}</td><td>{}</td></tr></table></div>"#,
        esc(&data.program_file),
        time(&data.total),
        tool_order(data)
    );
    let _ = write!(
        o,
        r#"<p class="muted">Time basis: {}. The time comes from the simulation trace of the export (the same number every rs_cam surface shows); tool changes, probing and pauses add to it.</p>"#,
        esc(&data.total.label()),
    );
    if split_files.is_empty() {
        if let Some(note) = &data.split_note {
            let _ = write!(o, "<p>{}</p>", esc(note));
        }
    } else {
        o.push_str(
            "<p>The folder beside the cut file has the same program cut at each tool change, \
             one file per tool segment. Use them to restart after a stop, or to run one tool at \
             a time:</p><ul>",
        );
        for f in split_files {
            let _ = write!(o, r#"<li class="mono">{}</li>"#, esc(&f.name));
        }
        o.push_str("</ul>");
    }
    o.push_str("</section>");
}

fn tool_order(data: &RunBookData) -> String {
    let mut s = String::new();
    for seg in data.setups.iter().flat_map(|p| p.segments.iter()) {
        let _ = write!(s, r#"<span class="t">{}</span> "#, t_label(seg.tool_number));
    }
    s
}

fn t_label(number: Option<u32>) -> String {
    number.map_or_else(|| "T?".to_owned(), |n| format!("T{n}"))
}

fn tools_panel(o: &mut String, data: &RunBookData) {
    o.push_str(r#"<section class="panel"><h2>Tools</h2><div class="tbl"><table><tr><th>T</th><th>Tool</th><th>Diameter</th><th>Stick-out</th><th>Used in</th></tr>"#);
    for (ti, card) in data.tools.iter().enumerate() {
        let fact = |label: &str| {
            card.facts
                .iter()
                .find(|f| f.label == label)
                .map_or_else(String::new, |f| {
                    format!(
                        "{} <span class=\"muted\">({})</span>",
                        esc(&f.value),
                        esc(&f.known)
                    )
                })
        };
        let used: Vec<String> = data
            .setups
            .iter()
            .flat_map(|p| {
                p.segments
                    .iter()
                    .filter(move |s| s.tool == ti)
                    .map(move |s| format!("{} {}", p.name, s.letter))
            })
            .collect();
        let _ = write!(
            o,
            r#"<tr><td><span class="t">{}</span></td><td>{} <span class="muted">{}</span></td><td>{}</td><td>{}</td><td>{}</td></tr>"#,
            t_label(card.number),
            esc(&card.name),
            esc(&card.kind),
            fact("Diameter"),
            fact("Stick-out"),
            esc(&used.join(", "))
        );
    }
    o.push_str("</table></div></section>");
}

fn safety_panel(o: &mut String, data: &RunBookData) {
    let (total, errors) = data.machine_safety;
    if total == 0 && data.feeds_cautions.is_empty() {
        return;
    }
    o.push_str(r#"<section class="panel"><h2>Before you start</h2>"#);
    if errors > 0 {
        let _ = write!(
            o,
            r#"<div class="caution"><b>Caution:</b> the machine-safety pass found {errors} errors in {total} findings. Do not run the program until you fix them.</div>"#
        );
    } else if total > 0 {
        let _ = write!(
            o,
            r#"<div class="caution"><b>Note:</b> the machine-safety pass found {total} findings, none at error severity.</div>"#
        );
    }
    for c in &data.feeds_cautions {
        let _ = write!(o, r#"<div class="caution"><b>Feeds:</b> {}</div>"#, esc(c));
    }
    o.push_str("</section>");
}

fn setup_panel(o: &mut String, data: &RunBookData, si: usize) {
    let Some(p) = data.setups.get(si) else {
        return;
    };
    let _ = write!(
        o,
        r#"<section class="panel"><div class="chips"><h2>Setup {}: {}</h2><span class="chip">{} up</span><span class="chip">rotation {}</span><span class="chip">{}</span></div>"#,
        p.number.map_or_else(|| "-".to_owned(), |n| n.to_string()),
        esc(&p.name),
        esc(&p.face_up),
        esc(&p.rotation),
        if p.segments.is_empty() {
            "no cut".to_owned()
        } else {
            time(&p.time)
        }
    );
    if let Some(flip) = &p.flip {
        let _ = write!(
            o,
            r#"<div class="caution"><b>Flip:</b> {}</div>"#,
            esc(flip)
        );
    }
    let _ = write!(
        o,
        r#"<div class="zero"><b>Zero.</b> XY: {}. Z datum: {}. {}</div>"#,
        esc(&p.xy_datum),
        esc(&p.z_datum),
        esc(&p.zero.text())
    );
    if !p.notes.is_empty() {
        let _ = write!(o, "<p>{}</p>", esc(&p.notes));
    }
    list(o, "Clamps and obstacles", &p.clamps);
    list(o, "Dowels", &p.pin_lines);
    if p.pin_lines.is_empty() {
        list(o, "Alignment pins", &p.pins);
    }
    list(o, "Stock changes", &p.stock_changes);
    if let Some(fig) = &p.overview {
        figure(o, fig);
    }
    if let Some(top) = &p.top_view {
        let _ = write!(
            o,
            r#"<figure class="fig">{top}<figcaption>Top view in the program frame (mm): the stock, the clamps, the dowels and the zero.</figcaption></figure>"#
        );
    }
    if p.segments.is_empty() {
        o.push_str("</section>");
        return;
    }
    let sid = si + 1;
    let _ = write!(
        o,
        r#"<ol class="steps"><li><input type="checkbox" data-id="s{sid}-set" aria-label="done"><div class="what"><b>Stock on the bed, {} up, clamps on. Zero XY: {}. {}</b></div></li>"#,
        esc(&p.face_up),
        esc(&p.xy_datum),
        esc(&p.zero.text())
    );
    for seg in &p.segments {
        let first = first_use(data, si, seg);
        segment_step(o, data, sid, seg, first.as_ref());
    }
    o.push_str("</ol></section>");
}

fn list(o: &mut String, title: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    let _ = write!(o, "<div><h3>{}</h3><ul>", esc(title));
    for item in items {
        let _ = write!(o, "<li>{}</li>", esc(item));
    }
    o.push_str("</ul></div>");
}

/// The first segment of the program that uses the tool of `seg`, as
/// `(setup name, letter)`, when it is not `seg` itself.
fn first_use(data: &RunBookData, si: usize, seg: &ToolSegment) -> Option<(String, char)> {
    for (i, p) in data.setups.iter().enumerate() {
        for s in &p.segments {
            if s.tool == seg.tool {
                return if i == si && s.letter == seg.letter {
                    None
                } else {
                    Some((p.name.clone(), s.letter))
                };
            }
        }
    }
    None
}

fn segment_step(
    o: &mut String,
    data: &RunBookData,
    sid: usize,
    seg: &ToolSegment,
    earlier: Option<&(String, char)>,
) {
    let card = data.tools.get(seg.tool);
    let start = match seg.start {
        ToolStart::First => "Load",
        ToolStart::Change => "Tool change to",
        ToolStart::Kept => "Keep",
    };
    let _ = write!(
        o,
        r#"<li><input type="checkbox" data-id="s{sid}-{}" aria-label="done"><div class="what"><h3>{} {start} <span class="t">{}</span> {} · {}</h3>"#,
        seg.letter,
        seg.letter,
        t_label(seg.tool_number),
        esc(card.map_or("", |c| c.name.as_str())),
        time(&seg.time)
    );
    if let Some(file) = &seg.file {
        let _ = write!(o, r#"<p class="mono">{}</p>"#, esc(file));
    }
    if let Some((setup, letter)) = earlier {
        // The operator asked for the tool dimensions at each tool change,
        // so a tool that comes back shows its full card again.
        let _ = write!(
            o,
            "<p class=\"muted\">The same tool as {} {letter}.</p>",
            esc(setup)
        );
    }
    if let Some(card) = card {
        o.push_str(r#"<div class="toolcard"><div class="tbl"><table class="facts"><tr><th>Tool value</th><th>Value</th><th>Known</th></tr>"#);
        for f in &card.facts {
            let _ = write!(
                o,
                "<tr><td>{}</td><td>{}</td><td class=\"muted\">{}</td></tr>",
                esc(f.label),
                esc(&f.value),
                esc(&f.known)
            );
        }
        o.push_str("</table>");
        for n in &card.notes {
            let class = match n.kind {
                super::ToolNoteKind::Collet => "collet",
                super::ToolNoteKind::Caution => "caution",
                super::ToolNoteKind::Check => "check",
            };
            let _ = write!(o, "<p class=\"{class}\">{}</p>", esc(&n.text));
        }
        o.push_str("</div><div>");
        if let Some(svg) = &card.profile {
            o.push_str(svg);
        }
        o.push_str("</div></div>");
    }
    o.push_str(r#"<div class="tbl"><table><tr><th>Op</th><th>Time</th><th>Feeds</th><th>Warnings</th></tr>"#);
    for op in &seg.ops {
        let _ = write!(
            o,
            r#"<tr><td><b>{}</b><br><span class="muted">{}</span></td><td>{}</td><td>{} rpm<br><span class="muted">{}</span></td><td>{}</td></tr>"#,
            esc(&op.name),
            esc(&op.op_label),
            time(&op.time),
            op.rpm,
            esc(op.feeds.as_deref().unwrap_or("")),
            esc(&op.warnings.join("; "))
        );
    }
    o.push_str("</table></div>");
    if let Some(fig) = &seg.sim {
        figure(o, fig);
    }
    o.push_str("</div></li>");
}

fn warnings_panel(o: &mut String, data: &RunBookData) {
    o.push_str(r#"<section class="panel"><h2>Known warnings in the files</h2>"#);
    if data.warning_groups.is_empty() {
        o.push_str("<p>The export names no warning.</p>");
    }
    for g in &data.warning_groups {
        let _ = write!(
            o,
            r#"<div><h3><span class="mono">{}</span> · {} <span class="chip">{}</span></h3><ul>"#,
            esc(g.id),
            esc(&g.face),
            esc(&g.danger)
        );
        for line in &g.lines {
            let _ = write!(o, "<li>{}</li>", esc(line));
        }
        o.push_str("</ul></div>");
    }
    let _ = write!(
        o,
        r#"<p class="tot">Total: {} ({})</p></section>"#,
        time(&data.total),
        esc(&data.total.label())
    );
}

#[cfg(test)]
mod tests {
    use super::{base64, duration};

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn durations_read_as_the_operator_reads_them() {
        assert_eq!(duration(25.0), "25 s");
        assert_eq!(duration(1860.0), "31 min");
        assert_eq!(duration(10_260.0), "2 h 51 min");
    }
}
