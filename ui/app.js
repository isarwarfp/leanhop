"use strict";
const $ = (s) => document.querySelector(s),
  { tasks, mode, team } = JSON.parse($("#data").textContent);
const esc = (x) =>
  String(x ?? "").replace(
    /[<>"'&]/g,
    (c) =>
      ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[
        c
      ],
  );
const num = (n) =>
  typeof n !== "number"
    ? "—"
    : n.toLocaleString("en-US", { maximumFractionDigits: 1 });
const sum = (a, f) => a.reduce((s, t) => s + (f(t) ?? 0), 0);
const measured = (t) => t.input != null && t.output != null;
const total = (t) => (measured(t) ? t.input + t.output : null);
const pct = (a, b) => (b ? num((100 * a) / b) + "%" : "—");
const units = (n, unit) => num(n) + " " + unit + (n === 1 ? "" : "s");
const time = (s) =>
  s == null
    ? "—"
    : s < 60
      ? s + "s"
      : s < 3600
        ? Math.floor(s / 60) + "m " + (s % 60) + "s"
        : Math.floor(s / 3600) + "h " + Math.floor((s / 60) % 60) + "m";
const date = (s) =>
  new Date(s).toLocaleDateString("en-US", {
    day: "numeric",
    month: "short",
    timeZone: "UTC",
  });
const compact = (x) => (x >= 1000 ? num(x / 1000) + "k" : num(x));
const unique = (a) => [...new Set(a)].sort();
const agents = (t) =>
  unique(t.turns.map((u) => u.agent)).join(", ") || "Unknown";
const tokens = (t) => t.observed_tokens;
const full = (t) => t.usage_complete;
const tokenLabel = (t) =>
  num(tokens(t)) + (tokens(t) != null && !full(t) ? "*" : "");
const colors = ["#128874", "#61d1b3", "#776add", "#508ece", "#df8048"];
const statuses = {
  Merged: colors[0],
  Review: colors[2],
  Open: colors[3],
  Failed: colors[4],
};
const paths = {
  Trajectory: "M2 19l5-8 5 4 8-11m-6 0h6v6",
  Overview: "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z",
  Tasks: "M9 5h12M9 12h12M9 19h12M3 5h1M3 12h1M3 19h1",
  Usage: "M4 20v-7m8 7V4m8 16V9",
  Compare: "M4 20V4m8 16V4M4 8h14v4H4m0 4h17v4H4",
  Insights: "M12 2l2.4 7.6L22 12l-7.6 2.4L12 22l-2.4-7.6L2 12l7.6-2.4z",
  tokens: "M3 7l9-5 9 5-9 5z M3 12l9 5 9-5M3 17l9 5 9-5",
  hop: "M3 16l5-8 7 8 6-10M15 6h6v6",
  check: "M4 13l5 5L20 6",
  timer: "M12 7v5l4 2 M2 12a10 10 0 1 1 20 0a10 10 0 1 1-20 0",
  download: "M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4",
};
const icon = (name, size = 18) =>
  `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="${paths[name]}"/></svg>`;
const dot = (c) => `<i class="dot" style="--c:${c}"></i>`;
const link = (text, page) =>
  `<button class="link" data-page="${page}">${text} →</button>`;
const badge = (s) => `<span class="badge ${esc(s)}">${esc(s)}</span>`;
const bar = (parts, max) =>
  `<div class="bar">${parts.map(([v, c]) => `<i style="width:${max ? (v / max) * 100 : 0}%;--c:${c}"></i>`).join("")}</div>`;
const line = (name, value) =>
  `<div class="row statline"><span>${name}</span><b>${value}</b></div>`;
const legend = (items) =>
  `<div class="legend">${items.map(([name, color]) => `<span>${dot(color)}${name}</span>`).join("")}</div>`;
const table = (heads, rows) =>
  `<div class="scroll"><table><thead><tr>${heads.map((s) => `<th>${s}</th>`).join("")}</tr></thead><tbody>${rows.join("")}</tbody></table></div>`;
const card = (title, body, sub = "") =>
  `<section class="card"><h2>${title}</h2>${sub ? `<p>${sub}</p>` : ""}${body}</section>`;
const group = (a, f) => {
  const m = new Map();
  for (const t of a) {
    const key = f(t);
    if (!m.has(key)) m.set(key, []);
    m.get(key).push(t);
  }
  return [...m];
};
let page = "Overview",
  metric = "Tokens",
  sort = "Newest",
  query = "",
  rows = [];
const latest = tasks.reduce((x, t) => Math.max(x, Date.parse(t.at)), 0);
const select = (id, label, opts) =>
  `<select id="${id}" aria-label="${label}"><option value="">${label}</option>${opts.map((o) => `<option>${esc(o)}</option>`).join("")}</select>`;
$("#mode").textContent = mode;
$("#workspace").textContent = "Personal workspace";
$("#export").innerHTML = icon("download", 15) + "Export CSV";
$("#export").className = "btn";
$("#filters").innerHTML =
  select(
    "agent",
    "All agents",
    unique(tasks.flatMap((t) => t.turns.map((u) => u.agent))),
  ) +
  select("category", "All categories", unique(tasks.map((t) => t.category))) +
  select("period", "All dates", ["7 days", "30 days", "90 days"]);
function filter() {
  const a = $("#agent").value,
    c = $("#category").value,
    days = parseInt($("#period").value);
  return tasks.filter(
    (t) =>
      (!a || t.turns.some((u) => u.agent === a)) &&
      (!c || t.category === c) &&
      (!days || Date.parse(t.at) > latest - days * 86400000),
  );
}
function spark(values, color) {
  if (values.length < 2) return "";
  const top = Math.max(1, ...values);
  const points = values
    .map((v, i) => `${(i * 94) / (values.length - 1)},${29 - (v * 25) / top}`)
    .join(" ");
  return `<svg class="spark" aria-hidden="true" viewBox="0 0 94 32"><polygon points="0,32 ${points} 94,32" fill="${color}" opacity=".085"/><polyline points="${points}" fill="none" stroke="${color}" stroke-width="2.1" stroke-linejoin="round" stroke-linecap="round"/></svg>`;
}
function metricCard(name, v, sub, i, values, k) {
  const c = colors[i];
  return `<div class="card metric"><div class="metricname"><i style="background:${c}17;color:${c}">${icon(k, 17)}</i>${name}</div><div class="row"><div class="big">${v}</div>${spark(values, c)}</div><small>${sub}</small></div>`;
}
function series() {
  const groups = group(rows.slice().reverse(), (t) => t.at.slice(0, 10));
  const step = Math.ceil(groups.length / 14) || 1,
    out = [];
  for (let i = 0; i < groups.length; i += step) {
    const slice = groups.slice(i, i + step);
    const batch = slice.flatMap((x) => x[1]),
      turns = batch.flatMap((t) => t.turns);
    out.push({
      when: date(slice[0][0]),
      end: date(slice.at(-1)[0]),
      count: batch.length,
      Tokens: [
        sum(turns.filter(measured), (u) => u.input),
        sum(turns.filter(measured), (u) => u.output),
      ],
      Hops: [sum(batch, (t) => t.hops)],
      Checks: [
        sum(batch, (t) => t.passed),
        sum(batch, (t) => t.checks - t.passed),
      ],
      merged: batch.filter((t) => t.status === "Merged").length,
      seen: turns.filter(measured).length,
      turns: turns.length,
    });
  }
  return out;
}
function metrics(d) {
  const turns = rows.flatMap((t) => t.turns),
    merged = rows.filter((t) => t.status === "Merged").length;
  const checks = sum(rows, (t) => t.checks),
    passed = sum(rows, (t) => t.passed);
  const hops = sum(rows, (t) => t.hops);
  return `<div class="grid">${metricCard(
    "Observed tokens",
    turns.some(measured) ? num(sum(turns, total)) : "—",
    `${turns.filter(measured).length} of ${turns.length} turns measured`,
    0,
    d.map((x) => sum(x.Tokens, (v) => v)),
    "tokens",
  )}${metricCard(
    "Developer hops",
    num(hops),
    `${num(hops / rows.length)} per task · ${sum(rows, (t) => t.corrections)} corrections`,
    2,
    d.map((x) => x.Hops[0]),
    "hop",
  )}${metricCard(
    "Check pass rate",
    pct(passed, checks),
    `${num(passed)} of ${num(checks)} attempts passed`,
    3,
    d.map((x) => x.Checks[0]),
    "check",
  )}${metricCard(
    "Merged tasks",
    `${merged} <span style="font-size:18px;color:var(--muted)">/ ${rows.length}</span>`,
    `${pct(merged, rows.length)} of selected tasks`,
    4,
    d.map((x) => x.merged),
    "Tasks",
  )}</div>`;
}
function chart(d) {
  const cfg = {
    Tokens: [
      ["Input", colors[0]],
      ["Output", colors[1]],
    ],
    Hops: [["Developer turns", colors[2]]],
    Checks: [
      ["Passed", colors[0]],
      ["Other outcomes", colors[4]],
    ],
  }[metric];
  const max = Math.max(1, ...d.map((x) => sum(x[metric], (v) => v)));
  const scale = 10 ** Math.floor(Math.log10(max / 4));
  const top = 4 * Math.max(1, Math.ceil(max / 4 / (scale / 4)) * (scale / 4));
  const every = Math.max(1, Math.ceil(d.length / (innerWidth < 600 ? 5 : 9)));
  return `<section class="card"><div class="sectionhead"><h2>Activity over time</h2><div class="tabs">${["Tokens", "Hops", "Checks"].map((k) => `<button data-metric="${k}" class="${metric === k ? "active" : ""}" aria-pressed="${metric === k}">${k}</button>`).join("")}</div></div>${legend(cfg)}<div class="chart">
 ${[0, 1, 2, 3, 4].map((i) => `<div class="guideline" style="bottom:${i * 25}%"><span>${compact((top * i) / 4)}</span></div>`).join("")}
 <div class="columns">${d
   .map((x, i) => {
     const values = x[metric],
       all = sum(values, (v) => v);
     const note = `${x.when}${x.when === x.end ? "" : " – " + x.end} · ${x.count} tasks\n${cfg.map(([l], i) => l + "  " + num(values[i])).join("\n")}\n${x.seen}/${x.turns} turns measured`;
     return `<div class="column" tabindex="0" role="img" aria-label="${esc(note)}" data-tip="${esc(note)}"><div class="stack" style="height:${(all / top) * 100}%">${values.map((v, j) => `<i style="--c:${cfg[j][1]};height:${all ? (v / all) * 100 : 0}%"></i>`).join("")}</div><small>${i % every ? "" : x.when}</small></div>`;
   })
   .join(
     "",
   )}</div></div><small>By task start · UTC · ${d.length} active ${d.some((x) => x.when !== x.end) ? "periods" : "days"}</small></section>`;
}
function ring() {
  let from = 0;
  const parts = Object.entries(statuses).map(([name, c]) => {
    const n = rows.filter((t) => t.status === name).length;
    const p = { name, c, n, from, to: from + (100 * n) / rows.length };
    from = p.to;
    return p;
  });
  return card(
    "Delivery status",
    `<div class="ring" style="background:conic-gradient(${parts.map((p) => `${p.c} ${p.from}% ${p.to}%`).join(",")})"><div><b>${rows.length}</b><small>Tasks</small></div></div><div class="statuslist">${parts.map((p) => `<div class="row"><span class="key">${dot(p.c)}${p.name}</span><span class="right"><b>${p.n}</b><small>${pct(p.n, rows.length)}</small></span></div>`).join("")}</div>`,
  );
}
function list(all) {
  const visible = all ? rows : rows.slice(0, 5);
  const tools = all
    ? `<div class="filters"><input type="search" id="query" placeholder="Find a task…" aria-label="Find a task" value="${esc(query)}"><select id="sort" aria-label="Task sort">${["Newest", "Most tokens", "Most hops", "Most corrections"].map((s) => `<option ${sort === s ? "selected" : ""}>${s}</option>`).join("")}</select></div>`
    : link("View all tasks", "Tasks");
  return `<section class="card tablecard"><div class="sectionhead"><h2>${all ? rows.length + " tasks" : "Recent tasks"}</h2>${tools}</div>${table(
    [
      "Task",
      "Agent",
      "Hops",
      "Tokens",
      "Checks passed",
      "Observed time",
      "Status",
    ],
    visible.map(
      (t) =>
        `<tr data-task="${tasks.indexOf(t)}"><td><button class="name">${esc(t.id)}</button><small>${esc(t.category)} · ${date(t.at)}</small></td><td>${esc(agents(t))}</td><td>${t.hops}</td><td>${tokenLabel(t)}</td><td>${t.checks ? t.passed + " / " + t.checks : "—"}</td><td>${time(t.active)}</td><td>${badge(t.status)}</td></tr>`,
    ),
  )}<div style="padding:11px 22px"><small>* Partial usage &nbsp; · &nbsp; — Unavailable &nbsp; · &nbsp; Time includes complete turn intervals only.</small></div></section>`;
}
function usage() {
  const turns = rows.flatMap((t) => t.turns);
  function breakdown(key, title) {
    const groups = group(turns, (u) => u[key])
      .map(([label, ts]) => ({ label, ts, total: sum(ts, total) }))
      .sort((a, b) => b.total - a.total);
    return card(
      title,
      `<div class="bars">${groups
        .map(
          (g) =>
            `<div class="row"><b>${esc(g.label)}</b><span>${g.ts.some(measured) ? num(g.total) : "—"} <small> · ${g.ts.filter(measured).length}/${g.ts.length} turns</small></span></div>${bar(
              [
                [sum(g.ts.filter(measured), (u) => u.input), colors[0]],
                [sum(g.ts.filter(measured), (u) => u.output), colors[1]],
              ],
              groups[0].total,
            )}`,
        )
        .join("")}</div>${legend([
        ["Input", colors[0]],
        ["Output", colors[1]],
      ])}`,
    );
  }
  const advice = rows.flatMap((t) =>
    t.events.filter((e) => e.kind === "advisor.used"),
  );
  const known = advice.filter(
    (e) => e.data.input != null && e.data.output != null,
  );
  const advisory = sum(known, (e) => e.data.input + e.data.output);
  return `<div class="pair">${breakdown("agent", "Coding agents")}${breakdown("model", "Reported models")}</div>
 <div class="pair">${card(
   "By use case",
   table(
     ["Category", "Tasks", "Hops", "Merged", "Tokens"],
     group(rows, (t) => t.category).map(
       ([c, ts]) =>
         `<tr><td>${esc(c)}</td><td>${ts.length}</td><td>${sum(ts, (t) => t.hops)}</td><td>${ts.filter((t) => t.status === "Merged").length}</td><td>${ts.some((t) => tokens(t) != null) ? num(sum(ts, tokens)) : "—"}</td></tr>`,
     ),
   ),
 )}${card(
   "Measurement coverage",
   line("Agent turns", turns.length) +
     line("Missing usage", turns.filter((t) => !measured(t)).length) +
     line(
       "Capture gaps",
       sum(rows, (t) => t.gaps),
     ) +
     line(
       "Workflow tokens",
       rows.every((t) => t.workflow_tokens != null)
         ? num(sum(rows, (t) => t.workflow_tokens))
         : "—",
     ) +
     line("Advisor requests", advice.length) +
     line("Advisor tokens", known.length ? num(advisory) : "—") +
     line("Usage records", `${known.length} / ${advice.length} advisor calls`),
 )}</div>`;
}
function compare() {
  const metricRows = group(rows, (t) =>
    JSON.stringify([t.repo, t.category, t.brief]),
  ).map(([, ts]) => {
    const coverage = ts.filter((t) => t.workflow_tokens != null);
    const sorted = coverage.map((t) => t.workflow_tokens).sort((a, b) => a - b);
    const half = Math.floor(sorted.length / 2);
    const median = sorted.length
      ? (sorted[half] + sorted[Math.floor((sorted.length - 1) / 2)]) / 2
      : null;
    const checks = ts
      .map((t) => t.events.find((e) => e.kind === "check.finished"))
      .filter(Boolean);
    const merged = ts.filter((t) => t.status === "Merged");
    return {
      label: [ts[0].repo, ts[0].category, ts[0].brief || "No variant"]
        .filter(Boolean)
        .join(" / "),
      count: ts.length,
      first: checks.filter((e) => e.data.result === "pass").length,
      checked: checks.length,
      complete: coverage.length,
      median,
      merged: merged.length,
      hops: sum(ts, (t) => t.hops) / ts.length,
      corrections: sum(ts, (t) => t.corrections),
    };
  });
  metricRows.sort((a, b) => a.label.localeCompare(b.label));
  const max = Math.max(1, ...metricRows.map((r) => r.median ?? 0));
  const content = metricRows
    .map(
      (r) =>
        `<div class="row"><strong>${esc(r.label)}</strong><span>${num(r.median)} <small> · ${r.complete}/${r.count} measured</small></span></div>${bar([[r.median, colors[2]]], max)}`,
    )
    .join("");
  const quality = metricRows
    .map(
      (r) =>
        `<div class="row"><strong>${esc(r.label)}</strong><b>${pct(r.merged, r.count)}</b></div>${bar([[r.merged, colors[0]]], r.count)}`,
    )
    .join("");
  const shared = team
    ? `<section class="card tablecard"><div class="sectionhead"><div><h2>Team · ${esc(team.team)}</h2><p>All shared summaries · local filters do not apply · minimum ${num(team.minimum_members)} members per category</p></div></div>${
        team.categories.length
          ? table(
              [
                "Use case",
                "Members",
                "Tasks",
                "Merged",
                "Mean hops",
                "Median tokens",
                "Measured",
                "Checks",
              ],
              team.categories.map(
                (r) =>
                  `<tr><td>${esc(r.category)}</td><td>${num(r.members)}</td><td>${num(r.tasks)}</td><td>${num(r.merged)}</td><td>${num(r.mean_hops)}</td><td>${num(r.median_tokens)}</td><td>${num(r.measured)}</td><td>${num(r.passed)} / ${num(r.checks)}</td></tr>`,
              ),
            )
          : '<div class="empty">No groups meet the reporting threshold.</div>'
      }</section>`
    : "";
  const feedback = rows.flatMap((t) =>
    t.events.filter((e) => e.kind.startsWith("suggestion.")),
  );
  return (
    shared +
    `<div class="pair">${card("Median workflow tokens", `<div class="bars">${content}</div>`, "Agent and advisor usage · complete records only")}${card("Merge rate", `<div class="bars">${quality}</div>`, "Includes open and failed tasks")}</div>
 <section class="card tablecard"><div class="sectionhead"><div><h2>Brief variants</h2><p>Grouped by repository, category and brief. Differences are descriptive. Savings remain unproven.</p></div></div>${table(
   [
     "Group",
     "Tasks",
     "First check passed",
     "Merged",
     "Mean hops",
     "Corrections",
     "Token coverage",
   ],
   metricRows.map(
     (r) =>
       `<tr><td>${esc(r.label)}</td><td>${r.count}</td><td>${r.checked ? r.first + " / " + r.checked : "—"}</td><td>${r.merged}</td><td>${num(r.hops)}</td><td>${r.corrections}</td><td>${pct(r.complete, r.count)}</td></tr>`,
   ),
 )}</section>` +
    card(
      "Recommendation feedback",
      ["accepted", "applied", "declined"]
        .map((k) =>
          line(
            k[0].toUpperCase() + k.slice(1),
            feedback.filter((e) => e.data.decision === k).length,
          ),
        )
        .join(""),
      "Counts explicit decisions and applications separately.",
    )
  );
}
function insights() {
  const tips = rows.flatMap((t) => t.tips.map((x) => ({ ...x, t })));
  return `<div class="pair">${card("Suggestions to test", tips.length ? tips.map((x) => `<div class="insight"><h3>${esc(x.title)}</h3><p>${esc(x.detail)}</p><button class="link" data-task="${tasks.indexOf(x.t)}">${esc(x.t.id)} →</button><small>Evidence · ${esc(x.evidence.filter(Boolean).join(" · "))}</small></div>`).join("") : "<p>No linked failure and rerun or scope change to review.</p>", "Derived from recorded events. Token savings are unknown.")}${card(
    "Review signals",
    line(
      "Corrections",
      sum(rows, (t) => t.corrections),
    ) +
      line(
        "Review records",
        sum(rows, (t) => t.reviews),
      ) +
      line("Approved merge heads", rows.filter((t) => t.approved).length) +
      line(
        "Tool completions",
        sum(rows, (t) => sum(t.turns, (u) => u.tools)),
      ) +
      line(
        "File changes",
        sum(rows, (t) => sum(t.turns, (u) => u.edits)),
      ) +
      "<p>Costs alone do not measure quality. Compare similar tasks with the same acceptance checks.</p>",
  )}</div>`;
}
function showTask(index) {
  const t = tasks[index],
    drawer = $("#drawer");
  const top = Math.max(1, ...t.turns.map((u) => total(u) ?? 0));
  drawer.innerHTML = `<header><h2>${esc(t.id)}</h2>${badge(t.status)}<button id="close" aria-label="Close task">✕</button></header><div class="details">
 <button class="primary" id="view-path" data-index="${index}" style="margin-bottom:18px">See trajectory and next steps →</button>
 <div class="grid">${card("Observed tokens", `<h1>${tokenLabel(t)}</h1><p>${t.turns.filter(measured).length} of ${t.turns.length} turns</p>`)}${card("Turn time", `<h1>${time(t.active)}</h1><p>${time(t.wall)} elapsed</p>`)}</div>
 ${card(
   "Turn breakdown",
   legend([
     ["Input", colors[0]],
     ["Output", colors[1]],
   ]) +
     `<div class="bars">${t.turns
       .map(
         (u, i) =>
           `<div class="row"><strong>${i + 1} · ${esc(u.agent)} / ${esc(u.model)}</strong><b>${num(total(u))}</b></div><small>${esc(u.status)} · ${time(u.seconds)} · ${num(u.input)} in / ${num(u.output)} out · ${units(u.tools, "tool")} · ${units(u.edits, "edit")}${u.distance == null ? "" : ` · ${pct(u.distance, 1)} text distance to merge`}</small>${u.prompt ? `<p>${esc(u.prompt)}</p>` : ""}${bar(
             [
               [u.input, colors[0]],
               [u.output, colors[1]],
             ],
             top,
           )}`,
       )
       .join("")}</div>`,
   `${t.hops} developer hops · ${units(t.sessions, "session")} · ${units(t.corrections, "correction")}`,
 )}
 ${card("Acceptance & review", line("Advisor tokens", num(t.advisor_tokens)) + line("Total workflow tokens", num(t.workflow_tokens)) + line("Checks passed", `${t.passed} / ${t.checks}`) + line("Recorded reviews", t.reviews) + line("Approval on merged head", t.approved ? "Observed" : "Unconfirmed") + t.tips.map((x) => `<p>${esc(x.title)}</p>`).join(""))}
 ${card("Evidence timeline", t.events.map((e) => `<details><summary>${esc(e.kind)} <small> · ${esc((e.at || e.received).replace("T", " ").slice(0, 19))} UTC</small></summary>${e.text ? `<p>${esc(e.text)}</p>` : ""}<pre>${esc(JSON.stringify({ ...e, text: undefined }, null, 2))}</pre></details>`).join(""), `${t.events.length} events · ${t.gaps} known gaps`)}
 </div>`;
  drawer.showModal();
  drawer.scrollTop = 0;
  $("#close").onclick = () => drawer.close();
}
function render() {
  rows = filter();
  if (page === "Tasks") {
    rows = rows.filter((t) => t.id.toLowerCase().includes(query.toLowerCase()));
    const f = {
      "Most tokens": tokens,
      "Most hops": (t) => t.hops,
      "Most corrections": (t) => t.corrections,
    }[sort];
    if (f) rows.sort((a, b) => f(b) - f(a));
  }
  $("#nav").innerHTML =
    "<small>Workspace</small>" +
    ["Overview", "Trajectory", "Tasks", "Usage", "Compare", "Insights"]
      .map(
        (p) =>
          `<button data-page="${p}" class="${p === page ? "active" : ""}" ${page === p ? 'aria-current="page"' : ""}>${icon(p)}${p}</button>`,
      )
      .join("");
  $("#title").textContent = {
    Overview: "Delivery overview",
    Trajectory: "Task trajectory",
    Tasks: "Task explorer",
    Usage: "Token usage",
    Compare: "Compare outcomes",
    Insights: "Workflow insights",
  }[page];
  $("#section").textContent = page;
  $("#subtitle").textContent =
    `${units(rows.length, "task")}${rows.length ? " · " + date(rows.reduce((a, t) => (a.at < t.at ? a : t)).at) + " – " + date(rows.reduce((a, t) => (a.at > t.at ? a : t)).at) : ""} · ${$("#agent").value ? "Includes all agents on matching tasks" : "All linked sessions"}`;
  const d = series();
  $("#content").innerHTML =
    page === "Tasks"
      ? list(true)
      : page === "Compare" && (rows.length || team)
        ? compare()
        : !rows.length
          ? '<div class="card empty"><h2>No matching tasks</h2><p>Change the filters or capture a task and generate a new report.</p></div>'
          : page === "Trajectory"
            ? pathView()
            : page === "Insights"
              ? insights()
              : metrics(d) +
                (page === "Usage"
                  ? usage()
                  : pathView() +
                    `<div class="pair">${chart(d)}${ring()}</div>${list(false)}`);
}
document.addEventListener("click", (e) => {
  if (e.target.closest("#copy-plan")) {
    copyPlan();
    return;
  }
  const point = e.target.closest("[data-turn]");
  if (point) {
    focusTurn = Number(point.dataset.turn);
    render();
    $(".picked")?.focus({ preventScroll: true });
    return;
  }
  if (e.target.closest("#view-path")) {
    selectPath(tasks[+$("#view-path").dataset.index]);
    $("#drawer").close();
    page = "Trajectory";
    render();
    window.scrollTo(0, 0);
    return;
  }
  const target = e.target.closest("[data-page],[data-metric],[data-task]");
  if (!target) return;
  const d = target.dataset;
  if (d.task != null) {
    showTask(+d.task);
    return;
  }
  if (d.page) {
    page = d.page;
    query = "";
    window.scrollTo(0, 0);
  }
  if (d.metric) metric = d.metric;
  render();
  if (d.metric)
    document.querySelector('[data-metric="' + metric + '"]').focus();
});
document.addEventListener("change", (e) => {
  if (e.target.tagName === "SELECT") {
    if (e.target.id === "path-task") {
      selectPath(tasks[+e.target.value]);
      render();
      $("#path-task").focus({ preventScroll: true });
      return;
    }
    if (e.target.id === "sort") sort = e.target.value;
    render();
  }
});
document.addEventListener("input", (e) => {
  if (e.target.id === "query") {
    query = e.target.value;
    render();
    $("#query").focus();
  }
});
const tip = $("#tip");
function tooltip(e) {
  const el = e.target.closest("[data-tip]");
  if (!el) {
    tip.hidden = true;
    return;
  }
  const b = el.getBoundingClientRect();
  tip.textContent = el.dataset.tip;
  tip.hidden = false;
  tip.style.left =
    Math.max(8, Math.min(innerWidth - tip.offsetWidth - 8, b.left)) + "px";
  tip.style.top = Math.max(8, b.top - tip.offsetHeight + 12) + "px";
}
document.addEventListener("mouseover", tooltip);
document.addEventListener("focusin", tooltip);
document.addEventListener("scroll", () => {
  const hovered = document.querySelector("[data-tip]:hover");
  if (hovered) tooltip({ target: hovered });
  else tip.hidden = true;
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") tip.hidden = true;
});
// A mobile toolbar can change viewport height while the reader is scrolling.
// Rebuild the turn plot only when its visible point count actually changes.
let visibleTurns = turnLimit();
window.addEventListener("resize", () => {
  const next = turnLimit();
  if (next === visibleTurns) return;
  visibleTurns = next;
  if (page === "Overview" || page === "Trajectory") render();
});
$("#export").onclick = () => {
  const field = (v) =>
    '"' +
    String(v ?? "")
      .replace(/^\s*[=+\-@]/, "'$&")
      .replaceAll('"', '""') +
    '"';
  const data = [
    [
      "Task",
      "Category",
      "Status",
      "Start UTC",
      "Agents",
      "Observed hops",
      "Measured tokens",
      "Advisor tokens",
      "Workflow tokens",
      "Complete usage",
      "Checks",
      "Passed",
      "Turn seconds",
      "Elapsed seconds",
      "Corrections",
      "Known gaps",
    ],
    ...rows.map((t) => [
      t.id,
      t.category,
      t.status,
      t.at,
      agents(t),
      t.hops,
      tokens(t),
      t.advisor_tokens,
      t.workflow_tokens,
      !!full(t),
      t.checks,
      t.passed,
      t.active,
      t.wall,
      t.corrections,
      t.gaps,
    ]),
  ];
  const a = document.createElement("a");
  a.href = URL.createObjectURL(
    new Blob([data.map((row) => row.map(field).join(",")).join("\r\n")], {
      type: "text/csv",
    }),
  );
  a.download = "leanhop-tasks.csv";
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
};
render();
