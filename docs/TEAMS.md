# Team learning and use-case benchmarks

**Pilot status.** The [loopback pilot](QUICKSTART.md) supports single-use invitation tokens, summary updates, revocation and pooled category statistics. The organizational identity, peer and industry features below are future designs.

**Design proposal.** Let developers discover which approaches work for similar tasks in their team. Later, compare with participating organizations in a chosen industry. An organization can use just the personal and team features without contributing to an external benchmark.

## What members would see

| View | Question | Visible data |
| --- | --- | --- |
| Personal | Did a different prompt help me on similar work? | My own task timelines, versioned briefs, outcomes and trends. |
| Peer comparison | How do my results compare with colleagues doing similar work? | My results alongside a distribution for comparable peers, excluding my own tasks. Named side-by-side comparisons require both members to opt in for a defined scope. |
| Team | Which practice should our team try next? | Task outcomes grouped by category, brief version and period, with unique contributors, coverage, variation and exceptions. |
| Industry, later | Do participating organizations see a similar pattern? | Published aggregate ranges in compatible categories, with dates, inclusion rules, sample size and uncertainty. No access to another organization's records. |

An individual can inspect their own records. Team leads see pooled outcomes by default. A reviewer can be invited to inspect a selected retrospective. Membership alone never grants access to raw prompts, source code or private task reports. A single token score is a poor proxy for engineering quality, consistent with the [SPACE framework](https://www.microsoft.com/en-us/research/publication/the-space-of-developer-productivity-theres-more-to-it-than-you-think/).

## Registration and data flow

1. An owner creates an organization and a team on a self-hosted LeanHop server. A member registers through an [OpenID Connect](https://openid.net/specs/openid-connect-core-1_0.html) identity provider, accepts a time-limited invitation and chooses a workspace. Identify accounts by issuer and subject. A user may belong to multiple teams.
2. The member connects a device, selects repositories and previews the shared fields. Private history stays on that device by default. A team workspace can upload **approved structured summaries only**. Team participation and industry contribution are separate choices.
3. The client sends an authenticated, versioned task contribution to the team API. Include a stable task key, contributor scope, category version, brief variant, bounded metrics, evidence coverage, outcome and revision. Exclude paths, commit hashes, provider session IDs, free text, credentials, line fingerprints and raw timestamps where period buckets suffice.
4. The server verifies active membership, project access and policy on every request. It derives the organization, team and member from authorized context. It writes accepted contributions to the team's PostgreSQL database and builds comparisons there. Clients never receive shared database credentials.
5. On removal, revoke sessions and device grants. Reject pending submissions by former members. Apply the agreed retention and deletion policy to prior contributions, derived comparisons, cached exports and future benchmark releases. Explain the limits of recalling previously downloaded reports.

### Shared data model

| Relation | Invariant |
| --- | --- |
| organizations, teams, projects | Organization is the tenant boundary. A project belongs to an authorized team. |
| users, memberships, invitations, device_grants | Roles are scoped to a team. Owners manage organization policy, maintainers manage membership and categories, members contribute and view eligible results. |
| shared_tasks, contributors | A collaboration has one team-issued task key and several contributors. Explicitly link handoffs. Never join work based on similar timestamps. |
| contributions, outcome_revisions | Deduplicate by team, shared task, contributor, producer and revision. Replace superseded revisions in current views. Keep one canonical delivery outcome per task. |
| categories, brief_variants, experiments | Versioned definitions, proposed practice, eligible population, start date, chosen checks and member decisions. |
| sharing_grants, audit_events, benchmark_releases | Record scope, policy version, withdrawals, authorized exports and the population eligible for each release. |

Scope foreign keys, uniqueness, caches, exports and background jobs by tenant and team. Use server-side authorization plus [PostgreSQL row security](https://www.postgresql.org/docs/current/ddl-rowsecurity.html) with a non-owner runtime role without bypass privileges. Bind tenant context to a transaction. Test reused connections, guessed IDs and cross-team joins using [OWASP's multi-tenant guidance](https://cheatsheetseries.owasp.org/cheatsheets/Multi_Tenant_Security_Cheat_Sheet.html).

## Categorize before comparing

Start with stable use cases. Keep domain, language, framework, declared complexity, agent, reported model, acceptance method and time period as separate dimensions. A team can map local labels onto the shared taxonomy. Assign a primary category at kickoff and allow multiple secondary tags. Store who assigned it, taxonomy version, corrections and original label. A model may suggest a category later. Let a human confirm or choose unknown. Do not infer complexity from the tokens being compared.

| Primary use case | Information to put in the brief | Outcome to check |
| --- | --- | --- |
| Bug fix | Reproduction, expected behavior, regression test | Does the regression test fail before the fix and pass after it? |
| API feature | Contract, error cases, compatibility constraints | Do contract and compatibility checks pass? |
| Refactor | Behavior to preserve, boundaries, existing tests | Does behavior remain stable without unplanned scope changes? |
| Database migration | Data invariants, rollout order, rollback conditions | Do migration and recovery checks pass on representative data? |
| Data export | Example input, exact output, escaping, filters | Do edge cases survive a round trip? |

### A synthetic team decision

Suppose a team is comparing two briefs for small CSV exports in the same project and period. The second version adds an example output row. These invented figures illustrate the proposed report.

| Brief | Tasks | Members | First check passed | Completed | Median tokens for complete usage records |
| --- | ---: | ---: | ---: | ---: | ---: |
| A · prose only | 20 | 8 | 12/20 | 18/20 | 9,000 (19 tasks) |
| B · example row | 20 | 8 | 16/20 | 18/20 | 8,000 (18 tasks) |

Version B has a 20 percentage point higher first-check pass rate in this sample. Completion is unchanged. Token coverage differs. The comparison cannot tell whether the example caused the difference. A reasonable next step is to try the example on comparable new tasks, balance assignments across contributors and measure regressions, review corrections and token use. This result gives no basis for using the same template for database migrations.

### Comparison rules

- Count a shared delivery once. Only sum disjoint usage with stable attribution. When overlap is uncertain, show incomplete coverage. Keep joint work in its own group for member comparisons.
- Show a task-weighted team result and a member-balanced summary separately. A prolific contributor should not silently define the typical member. Account for repeated measures per contributor when estimating uncertainty.
- Match on the use case, declared difficulty, relevant stack, model context, acceptance method and time window. Show excluded tasks and missing data. Compare trends within groups before pooling. Never equate a different mix of hard tasks with weaker performance.
- Define minimum contributors, organizations and observations per group before releasing comparisons. Suppress sparse results, including the remaining group after filters or self-exclusion. Limit overlapping queries that can reveal individuals. Withhold comparisons until those controls are set and tested.
- A recommendation states the population, observed effect, limitations, suggested change and checks for the next trial. Show “insufficient evidence” when a comparison is unstable. Track adoption separately from subsequent results.

## Industry benchmarks are a separate product decision

A future opt-in publisher could ingest only approved, bounded organization-level statistics for predefined categories and time windows. Require a common metric version, documented industry classification, participation rules, multiple independent organizations and controls on any one organization's influence. Never compute a global median by averaging team medians. Publish organization-level distributions with the weighting method disclosed.

A benchmark describes participating organizations. It is not representative of the whole industry by default. There is no industry dataset or numerical baseline today. Avoid cross-company raw event pooling. Before any release, review inference risks, withdrawal handling, query limits and whether a formal mechanism such as [differential privacy](https://www.nist.gov/publications/guidelines-evaluating-differential-privacy-guarantees) is needed. Small-group thresholds alone cannot establish anonymity.
