# GTM & Positioning

Status: Draft. Owner: PM. The doc the product lives or dies on. Everything here is a decision, not a suggestion.

## 1. Category

We are **not** entering "workflow automation." We are creating/naming a row: **git-native durable automation**.

One-line category statement (use verbatim in every README, HN post, landing page):

> **Git-native durable automation: crash-safe pipelines that live in your repo, run as one binary, and keep your data yours.**

Why a category, not a feature list: features invite comparison (you lose to n8n's 400 nodes). Categories invite adoption of a *worldview* (you win by defining the rules).

## 2. Positioning statement

**For** git-native platform engineers and small infra teams
**who** need webhook/AI pipelines that survive restarts and multi-day waits
**Meltink** is a single-binary durable workflow engine
**that** keeps logic in reviewable YAML, runs durable at-least-once execution on local SQLite, and sandboxes plugins with WASI
**unlike** n8n (SaaS-hidden logic, weak durability) and Temporal (needs a cluster + SDK)
**Meltink** lets you commit a workflow, kill the process, and watch it resume — with your data never leaving your disk.

## 3. The wedge (hero use case)

**Durable human-in-the-loop approval.**

- Trigger → park on `WaitForWebhook` → external approval (email/Slack/form) → resume → branch.
- Survives `kill -9`, restarts, days of waiting.
- n8n: bolt-on, unreliable at multi-day. Temporal: needs TS + a cluster. Meltink: one binary + YAML + canvas.

**Lead every demo with this.** The Stripe pipe and LLM pipe are secondary. Own one problem so completely that searching it finds us.

## 4. Target & anti-target

| | Who |
| --- | --- |
| **Beachhead** | Git-native platform engineer, small infra/devops team (2–20 people), already runs Docker/compose, hates SaaS-hidden logic |
| **Secondary** | Solo dev building durable webhook/AI glue |
| **Anti-target (say no)** | Enterprise needing multi-tenant SaaS today; non-technical ops users; anyone wanting 6000 app connectors; anyone needing 10k exec/s |

Naming the anti-target is positioning. "Not for everyone" builds trust with the ones it *is* for.

## 5. Channels (where devs already are)

| Channel | Play | Priority |
| --- | --- | --- |
| **GitHub** | Public repo, `awesome-meltink-workflows`, `filename:.meltink.yaml` search as funnel, GitHub Action for CI | P0 |
| **Show HN** | "Show HN: Durable workflows in git, one binary, survives kill -9" — lead with the demo | P0 |
| **r/selfhosted, r/devops, r/rust** | Migration story ("from n8n to git-native") | P0 |
| **awesome-selfhosted / awesome-rust PRs** | Listing | P1 |
| **Temporal/n8n migration posts** | "Durable approvals without a cluster" | P1 |
| **Demo video (30s)** | kill -9 → resume. The single shareable artifact. | P0 |
| **Discord** | Support + community nodes | P1 |

No paid ads at MVP. Developer tools spread through artifacts (repos, demos, posts), not campaigns.

## 6. The 3-week demand test (before v0.1)

Invert the build-then-launch trap. Prove pull first:

- **Week 1:** hand-run durable-approval demo + landing page + waitlist.
- **Week 2:** 20 outreach conversations (target persona). Ask: "would you run this on a real workflow?"
- **Week 3:** sign **10 design partners** who commit a real workflow.
- **Go/no-go:** < 3 design partners ⇒ the wedge is wrong or the pitch is wrong. Fix before writing v0.2.

Design partners' real workflows become the node roadmap. They are the ecosystem seed.

## 7. Pricing (open-core)

| Tier | What | Price |
| --- | --- | --- |
| **Community** | Single binary, all local features, Apache-2.0 core | Free forever |
| **Team** (v0.3+) | Hosted sync, shared Studio, SSO, audit log, team registry | Per-seat/mo |
| **Enterprise** (later) | Self-hosted control plane, support, SLA | Annual |

Principle: **the local product is free and complete.** Monetize collaboration and hosting, never the core durability. Land via git, expand via team, monetize via cloud.

## 8. Launch sequence

1. Private design-partner period (10 partners, 4–6 weeks).
2. Public repo + `PROOF.md` (reproducible benchmarks) + demo video.
3. Show HN + r/selfhosted + Rust/DevOps posts, same week.
4. `awesome-*` listings + a "write your first node in an afternoon" guide.
5. v0.2 with read-only Studio; two-way editing as a headline v0.3 if demand pulls it.

## 9. Ecosystem flywheel (the 10/10 → 100/10 seed)

- **25–30 built-in nodes at launch** (not 5). See `04-node-catalog.md` "launch node set".
- **10-minute custom node path** (WASI + `docs/09-plugin-authoring.md`).
- **`awesome-meltink-workflows`** seeded with 50 curated workflows.
- **Open the spec** (`29-open-standard.md`): `.meltink.yaml` + WIT published as a standard; Meltink is the reference implementation.
- Registry (signed, digest-pinned) at v0.3 → flywheel spins.

## 10. Messaging do / don't

| Do | Don't |
| --- | --- |
| "Survives kill -9." | "Enterprise-grade orchestration platform." |
| "One binary, your SQLite, your git." | "Cloud-native scalable." |
| "At-least-once + idempotency keys." | "Exactly-once." |
| "Single node, small teams." | "Replaces Temporal." |
| Show the diff. | Show a logo wall. |

## 11. Success signals

- 10 design partners pre-v0.1.
- `filename:.meltink.yaml` GitHub hits growing week over week.
- First community-authored node merged.
- First "we migrated from n8n" post.
- Waitlist → activation rate on the durable-approval flow.
