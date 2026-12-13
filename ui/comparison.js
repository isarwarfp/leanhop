// Count a pair only when both of its runs remain in the current selection.
function selectedPairs() {
  const ids = new Set(rows.map((t) => t.id));
  return rows.map((t) => t.comparison).filter((p) => p && ids.has(p.baseline));
}

// Pool tokens before computing a rate so small trials do not dominate.
function impact(pairs) {
  const valid = pairs.filter((p) => !p.excluded);
  const a = sum(valid, (p) => p.baseline_tokens),
    b = sum(valid, (p) => p.assisted_tokens);
  const d = a - b;
  const direction = d > 0 ? "fewer" : d < 0 ? "more" : "unchanged";
  const label = !valid.length
    ? "No eligible pairs"
    : d === 0
      ? "No change"
      : (a ? pct(Math.abs(d), a) + " " : "") + direction + " tokens";
  return { a, b, d, label, valid };
}

function impactLink() {
  const pairs = selectedPairs();
  if (!pairs.length) return "";
  const { label, valid } = impact(pairs);
  return `<div class="card impactLink"><strong>${label}</strong> <span>${valid.length} of ${pairs.length} pairs eligible · ${esc(mode)}${pairs.some((p) => p.baseline_passed && !p.assisted_passed) ? " · Check regressions" : ""}</span> ${link("Compare prompts", "Compare")}</div>`;
}

function promptImpact() {
  const pairs = selectedPairs();
  if (!pairs.length)
    return `<div class="impact">${card("Token reduction unavailable", "<p>Supply --pairs with two runs of the same task, one original and one assisted. Keep both runs in the current filters. Usage alone cannot show what would have happened without assistance.</p>")}</div>`;
  const { a, b, d, label, valid } = impact(pairs);
  const max = Math.max(a, b, 1);
  const metric = (title, val, color) =>
    `<div class="row"><b>${title}</b><strong>${num(val)}</strong></div>${bar([[val, color]], max)}`;
  const change = (x) =>
    `<b class="${x > 0 ? "less" : x < 0 ? "more" : ""}">${x === 0 ? "No change" : num(Math.abs(x)) + (x > 0 ? " fewer" : " more")}</b>`;
  const types = group(pairs, (p) => p.prompt_type)
    .map(([name, set]) => {
      const s = impact(set);
      return `<div class="typeRow"><div class="row"><b>${esc(name)}</b><b class="${s.d > 0 ? "less" : s.d < 0 ? "more" : ""}">${s.label}</b></div>
   <small>${s.valid.length} of ${set.length} pairs eligible${s.valid.length ? " · " + num(s.a) + " → " + num(s.b) : ""}</small></div>`;
    })
    .join("");
  const passed = (key) => pairs.filter((p) => p[key]).length;
  const before = passed("baseline_passed"),
    after = passed("assisted_passed");
  const guard = `<div class="typeRow"><div class="row"><b>Final checks passed</b><b class="${after < before ? "more" : ""}">${before}/${pairs.length} → ${after}/${pairs.length}</b></div>
  <small>${after < before ? "Fewer assisted runs passed. Investigate before adopting." : "Original → assisted, including excluded pairs."}</small></div>`;
  const buttons = new Map(
    tasks.map((t, i) => [
      t.id,
      `<button class="name" data-task="${i}">${esc(t.id)}</button>`,
    ]),
  );
  const trials = table(
    [
      "Prompt type",
      "Original run",
      "Assisted run",
      "Original",
      "Assisted",
      "Difference",
    ],
    pairs.map(
      (p) =>
        `<tr><td>${esc(p.prompt_type)}</td><td>${buttons.get(p.baseline)}</td><td>${buttons.get(p.assisted)}</td><td>${num(p.baseline_tokens)}</td><td>${num(p.assisted_tokens)}</td><td>${p.excluded ? esc(p.excluded) : change(p.reduction_tokens) + (p.reduction_percent == null ? "" : " · " + num(Math.abs(p.reduction_percent)) + "%")}</td></tr>`,
    ),
  );
  return `<div class="impact"><div class="impactGrid">
 ${card(
   "Matched workflow tokens",
   `<div class="delta">${label}</div>${valid.length ? metric("Original", a, colors[2]) + metric("Assisted", b, colors[0]) : ""}
 <p>${valid.length} of ${pairs.length} pairs eligible · ${pairs.length - valid.length} excluded. ${valid.length ? change(d) + " tokens across eligible runs." : ""}</p>`,
   esc(mode) + " · Includes reported advisor calls",
 )}
 ${card("By prompt type", types + guard, "Percentages use total original tokens in each group.")}
 </div>
 <section class="card tablecard"><div class="sectionhead"><div><h2>Paired runs</h2><p>Only matches with complete usage and passing final checks count. Select a run to inspect its evidence.</p></div></div>${trials}
 <p class="impactNote">Input includes cache traffic. These differences measure volume, not price or proven savings. Pairing and use of assistance are declared by the operator.</p></section></div>`;
}
