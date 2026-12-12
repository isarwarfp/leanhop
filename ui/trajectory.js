"use strict";
let focusTask = null,
  focusTurn = null;
const pencil =
  '<svg aria-hidden="true" width="21" height="21" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="m4 15 11-11q2-2 4 0t0 4L8 19l-5 1zM13 6l5 4M4 15l4 4M12 20q4-1 9 0"/></svg>';

function selectPath(t) {
  focusTask = t;
  focusTurn = (t.trajectory.peak_turn || 1) - 1;
}

function turnLimit() {
  return innerWidth < 480 ? 3 : innerWidth < 1160 ? 4 : 6;
}

// Draw the actual token series. Missing points break the path. Only the
// visible slice changes with the viewport, never the denominator or scale.
function trace(t) {
  const { nodes, peak_turn } = t.trajectory;
  if (nodes.length === 1 && t.turns[0].requests?.length > 1) return "";
  if (!nodes.length)
    return '<div class="blank">No recorded turns yet. Run a prompt or import a saved agent log to see the path.</div>';
  const n = turnLimit();
  const start = Math.max(
    0,
    Math.min(focusTurn - Math.floor(n / 2), nodes.length - n),
  );
  const shown = nodes.slice(start, start + n);
  const max = Math.max(1, nodes[peak_turn - 1]?.tokens || 0);
  const h = 192,
    base = 161,
    w = 640;
  const points = shown.map((u, i) => ({
    ...u,
    x: ((i + 0.5) * w) / shown.length,
    y: u.tokens == null ? base : base - (u.tokens / max) * 109,
  }));
  let paths = "";
  for (let i = 1; i < points.length; i++) {
    const a = points[i - 1],
      b = points[i];
    if (a.tokens == null || b.tokens == null) continue;
    const mid = (a.x + b.x) / 2;
    const line =
      "M" +
      a.x +
      " " +
      a.y +
      " C" +
      mid +
      " " +
      a.y +
      " " +
      mid +
      " " +
      b.y +
      " " +
      b.x +
      " " +
      b.y;
    paths +=
      '<path d="' +
      line +
      "V" +
      base +
      "H" +
      a.x +
      'Z" fill="url(#wash)"/><path d="' +
      line +
      '" fill="none" vector-effect="non-scaling-stroke" stroke="#2559dc" stroke-width="3"/>';
  }
  const graph =
    '<svg class="curve" aria-hidden="true" viewBox="0 0 640 192" preserveAspectRatio="none"><defs><linearGradient id="wash" x1="0" x2="0" y1="0" y2="1"><stop stop-color="#527fee" stop-opacity=".24"/><stop offset="1" stop-color="#5a88fc" stop-opacity=".03"/></linearGradient></defs>' +
    paths +
    "</svg>";
  const dots = points
    .map((p, i) => {
      const selected = focusTurn === p.turn - 1;
      const label = p.label === "After correction" ? "After note" : p.label;
      const number = p.tokens == null ? "?" : num(p.tokens);
      return `<button class="stop ${selected ? "picked" : ""} ${p.tokens == null ? "missing" : ""}" style="--y:${p.y}px" data-turn="${p.turn - 1}" aria-pressed="${selected}" aria-label="Turn ${p.turn}, ${esc(p.label)}, ${p.tokens == null ? "unknown tokens" : number + " tokens"}"><span class="stopnum">${number}</span><i></i><span class="stopname">T${p.turn} · ${esc(label)}</span></button>`;
    })
    .join("");
  const step = (index, title) =>
    '<button class="step" data-turn="' +
    index +
    '" ' +
    (index < 0 || index >= nodes.length ? "disabled" : "") +
    ' aria-label="' +
    title +
    '">' +
    (title.startsWith("Prev") ? "‹" : "›") +
    "</button>";
  return `<div class="plot">${graph}${dots}</div><div class="tracenav"><span>Tokens per turn · Select a point</span><div>${step(focusTurn - 1, "Previous turn")}<b>${focusTurn + 1} / ${nodes.length}</b>${step(focusTurn + 1, "Next turn")}</div></div>`;
}

// Show only the request deltas that supplied the measured turn total.
function requestBreakdown(turn) {
  const calls = turn?.requests;
  if (!calls?.length) return "";
  const peak = calls.reduce(
    (best, call, i) => (total(call) > total(calls[best]) ? i : best),
    0,
  );
  const max = total(calls[peak]);
  const cache = calls.every((call) => call.cached != null)
    ? num(sum(calls, (call) => call.cached)) + " cached input tokens included"
    : "Cache coverage incomplete";
  const bars = calls
    .map((call, index) => {
      const height = max ? (total(call) / max) * 100 : 0;
      const tip = `#${index + 1} · ${num(call.input)} in · ${num(call.output)} out · ${num(call.cached)} cached`;
      return `<i title="${esc(tip)}" class="${index === peak ? "highest" : ""}" style="height:${height}%"></i>`;
    })
    .join("");
  const lines = calls
    .map(
      (call, index) => `<tr>
    <th scope="row">${index + 1}</th><td>${num(call.input)}</td>
    <td>${num(call.cached)}</td><td>${num(call.output)}</td>
    <td>${num(total(call))}</td></tr>`,
    )
    .join("");
  return `<section class="requests">
    <strong>${units(calls.length, "model request")}</strong> · Peak #${peak + 1} · ${num(max)} tokens
    <div class="requestbars" aria-hidden="true">${bars}</div>
    <div class="requestaxis"><span>Request 1</span><span>${num(max)} at peak</span><span>#${calls.length}</span></div>
    <small>${cache}. Cached input is counted once.</small>
    <details><summary>Inspect request totals</summary>
      <div class="requestlist" tabindex="0" role="region" aria-label="Tokens by request">
        <table><thead><tr><th>#</th><th>Input</th><th>Cached</th><th>Output</th><th>Total</th></tr></thead>
        <tbody>${lines}</tbody></table>
      </div>
    </details>
  </section>`;
}

function pathView() {
  if (!rows.includes(focusTask)) {
    const chosen = rows.reduce(
      (best, t) =>
        !best ||
        (t.trajectory.linked_tokens ?? -1) >
          (best.trajectory.linked_tokens ?? -1) ||
        (best.trajectory.linked_tokens == null &&
          !best.turns.length &&
          t.turns.length)
          ? t
          : best,
      null,
    );
    selectPath(chosen);
  }
  const t = focusTask,
    p = t.trajectory;
  const i = focusTurn,
    node = p.nodes[i],
    u = t.turns[i];
  const options = rows
    .map(
      (r) =>
        `<option value="${tasks.indexOf(r)}" ${r === t ? "selected" : ""}>${esc(r.id)}</option>`,
    )
    .join("");
  const percent =
    p.observed_tokens && node?.tokens != null
      ? pct(node.tokens, p.observed_tokens)
      : null;
  const reason =
    node?.label === "Correction"
      ? "A developer linked this prompt to a correction. Only some of this work may have been avoidable."
      : node?.label === "Scope change"
        ? "This prompt belongs to a revised requirement. Review it separately from corrections."
        : node?.label === "After correction"
          ? "A correction was noted earlier. No explicit link attributes these tokens to that note."
          : node?.tokens == null
            ? "Usage is missing. This turn is excluded from the observed total."
            : "This is observed usage. Check the prompt and outcome before deciding what to change.";
  const selected = !node
    ? ""
    : `<div class="readout"><div><strong>${node.turn === p.peak_turn ? "Peak · " : ""}Turn ${node.turn}</strong> · ${esc(node.label)}${percent ? " · <b>" + percent + " of measured tokens</b>" : ""}</div><div>${num(u.input)} in · ${num(u.output)} out · ${esc(u.agent)}${u.model === "Unknown" ? "" : " · " + esc(u.model)}</div><p>${reason}</p>${u.prompt ? `<details><summary>Read this prompt</summary><p>${esc(u.prompt)}</p></details>` : ""}${u.distance == null ? "" : `<small>${pct(u.distance, 1)} text distance to merged changes</small>`}</div>`;
  const label =
    t.gaps || !t.usage_complete ? "Partial coverage" : "Measured turns";
  const evidence = [...p.checks, ...p.nodes.map((n) => n.link).filter(Boolean)];
  const amount = p.linked_turns
    ? `<div class="assoc">${num(p.linked_tokens)} tokens on ${units(p.linked_turns, "linked correction turn")}</div>`
    : "";
  return `<div class="journey"><section class="card sheet"><div class="sectionhead"><div><small class="kicker">Task trajectory</small><h2>${tokenLabel(t)} <span>observed tokens</span></h2></div><select id="path-task" aria-label="Choose a task">${options}</select></div>
    <div class="pathmeta">${badge(t.status)}<span>${units(t.hops, "developer hop")} · ${label} ${t.measured_turns}/${t.turns.length}${t.checks ? ` · ${t.passed}/${t.checks} checks passed` : ""}</span></div>
    ${trace(t)}${requestBreakdown(u)}${selected}
    <button class="link source" data-task="${tasks.indexOf(t)}">Inspect events and checks →</button></section>
    <section class="card notebook"><div class="kicker">${pencil} Suggested experiment</div><h2>Next time</h2>${amount}<ol>${p.plan.map((s) => "<li>" + esc(s) + "</li>").join("")}</ol>
    <details class="brief"><summary>Preview the next prompt</summary><p>${esc(p.brief)}</p></details>
    <div class="notebottom"><button id="copy-plan" class="primary">Copy prompt</button><button class="link" data-task="${tasks.indexOf(t)}">Evidence${evidence.length ? " (" + evidence.length + ")" : ""} ↗</button></div><small id="feedback" aria-live="polite">Based on this task. Savings are unknown.</small></section></div>`;
}

async function copyPlan() {
  const text = focusTask.trajectory.brief;
  const area = $("#feedback");
  try {
    await navigator.clipboard.writeText(text);
    area.textContent = "Prompt copied. Fill in the brackets before sending.";
  } catch {
    const field = document.createElement("textarea");
    field.value = text;
    field.readOnly = true;
    field.setAttribute("aria-label", "Prompt to copy");
    area.replaceChildren(field);
    field.select();
  }
}
