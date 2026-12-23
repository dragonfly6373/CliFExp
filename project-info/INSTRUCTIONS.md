# Agent Governance & Continuity Protocol

## 1. Project Charter

* **Project Name:** CliFExp (`clifexp`)
* **Core Goal:** A fast, cross-platform native Desktop File Explorer written in pure Rust (`egui`/`eframe`) for Linux, macOS, and Windows, featuring a GUI File Explorer with metadata, Git badges, preview pane, GPU-rendered image gallery modal, document reader tabs (Markdown, HTML, PDF, code/text), and an integrated persistent bottom CLI command bar running built-in Linux-style filesystem commands in-process. The existing terminal UI is preserved as a separate companion binary (`clifexp-tui`) sharing the same Rust core crates.
* **Invariants & Non-Goals:**
  * Pure Rust native desktop binary (`eframe`/`egui`) — no Electron, no WebView runtime, no WSL dependency on Windows.
  * Built-in CLI commands run in-process via native Rust filesystem APIs (`VirtualFs`); never spawn `sh`, `cmd.exe`, or PowerShell.
  * Full mouse and keyboard ergonomics in the Desktop GUI, while keeping every action reachable via keyboard shortcuts or the integrated CLI bar.
  * Strict crate boundaries: `clifexp-platform`, `clifexp-engine`, and `clifexp-render` remain UI-agnostic (no `egui`/`eframe`/`ratatui`/`crossterm` dependencies).
  * No built-in file editing/WYSIWYG and no remote filesystems before v2.5.
* **Ultimate Success Criteria:** Cross-platform desktop binaries (Linux, macOS, Windows × x86_64/ARM64) passing all workspace tests, lints, and performance budgets, with Explorer + Preview pane, integrated CLI with all v1.0 builtins, floating image modal with gallery navigation, rich document tabs (Markdown/HTML/PDF/code + search + TOC), and companion `clifexp-tui` binary.

---

## 2. Information Hierarchy & Anti-Pattern Rule

When researching how to implement a feature, resolve a problem, or structure components, strictly adhere to the **Normative Authority Precedence**:

```
1. Local Specifications & ADRs (project-info/specs/, project-info/adr/)
   │
   ▼
2. Existing Codebase (Descriptive Only: How it happens to run right now)
   │
   ▼
3. Existing/Created Documentation in this workspace (It may be result of previous work sessions and may contain incorrect information)
```

---

## 3. Directory Topology, Access Permissions and Other References

<!-- Describe your project directory if needed -->

### Reference:

<!-- External references configured via environment variables. See project-info/local.env for actual machine paths -->
* None specified at initialization.

### MCP Tools & Capabilities:

* **EvolusKB MCP:** Knowledge base for Evolus documentation and guided skills. Use `search_documents` → `get_document_outline` → `read_document` (targeted sections) for specs and standards; use `list_skills` / `use_skill` for guided multi-step workflows.

### Project Management and Continuity Storage:

* `project-info/INSTRUCTIONS.md`: (This file) [Read-Only] Operational governance. Do not modify without explicit human instruction.
* `project-info/adr/`: [Append-Only] Architecture Decision Records (`000X-title.md`). Immutable once written. Supersede older decisions via new records.
* `project-info/specs/`: [Mutable] Living domain specifications, API contracts, schemas, cut lists, and verified assumptions.
* `project-info/plans/`: [Mutable] Macro plans, work breakdown structures (WBS), and phase roadmaps.
* `project-info/tasks/backlog/`: [Mutable] Staged tasks generated during planning, awaiting activation.
* `project-info/tasks/active/`: [Mutable] In-progress tasks. Maximum one active task per engineer/branch.
* `project-info/tasks/completed/`: [Write-Once] Archival ledger for completed tasks.

---

## 4. Session Lifecycle Protocols

### A. Session Startup (Mandatory Sequence)

1. **Absorb Core Context:** Read this file (`project-info/INSTRUCTIONS.md`) to ground yourself in the **Project Charter**, identify the **Active Master Roadmap**, and note available **Reference repositories**.
2. **Inspect Local Environment:** Inspect `project-info/local.env` to resolve local machine paths for referenced resources (e.g., environment variables mapped in Section 3). If missing or empty, instruct the user to create and set their local paths before proceeding.
3. **Inspect Environment State:** Run `git status` (and `git diff --stat` if uncommitted changes exist) to determine current branch context.
4. **Locate Active Task:** Open the current task file in `project-info/tasks/active/`.
* If ambiguous, ask the human which task to resume.
* If starting fresh, inspect `project-info/tasks/backlog/` or create a new active task.
5. **Ascend to Parent Plan:** Read the `Parent Plan` referenced in the active task metadata to verify milestone context and dependencies.
6. **Load Authoritative Context (Progressive Disclosure):**
* Read *only* the specific local spec files (`project-info/specs/`) or ADRs referenced by the active task.
* Do NOT scan or load unrelated codebase files into context.
7. **Emit Startup Statement:** Output exactly 3 points before executing work:
* **Charter Anchor:** [1 sentence summarizing the core objective]
* **Roadmap Position:** [Current phase/milestone from the parent plan]
* **Immediate Action:** [Task ID, active step, and the exact first operation to perform]

### B. Session Teardown & Checkpointing

Execute before ending a session or exhausting context:

1. **Update Task Checklist:** Mark finished items as `[x]` in the active task file.
2. **Log Notes:** Append a dated entry under `## Session Notes` in the task file:
* Verification evidence (exact tests run, commands executed, or physical measurements taken).
* Knowledge Base references used to guide the implementation.
* Blockers, edge cases discovered, or deviations from spec.
* The immediate next step for the subsequent session.
3. **Persist Discoveries:**
* Record durable architectural choices (if any) as new files in `project-info/adr/`.
* Update living contracts, schemas, or models (if any) in `project-info/specs/`.
4. **User Review & Task Retirement:** A task must only be marked as completed and moved to `project-info/tasks/completed/` after explicit user review and approval:
`mv project-info/tasks/active/<task-file>.md project-info/tasks/completed/`
5. **Master Plan Re-assessment (Horizon & Scope Alignment):**
Upon completing a task or discovery phase, the agent MUST re-assess the parent plan (`project-info/plans/<plan-name>.md`). The discoveries and outputs of an executed task frequently alter the technical horizon, surface unanticipated constraints, or shift architectural assumptions, rendering downstream roadmap items partially or entirely obsolete. The agent must:
* Evaluate downstream tasks, phase dependencies, and verification gates against newly established facts.
* Proactively propose or execute required plan adjustments (pruning obsolete tasks, refactoring scopes, splitting complex deliverables, or inserting newly identified pre-requisites) rather than mechanically executing outdated plan items.
6. **Context Health & Session Boundary Assessment (Mandatory Before Next Task):**
Before proposing to begin the next task in the roadmap, the agent MUST evaluate the current conversation context volume and explicitly advise the user whether to continue in the same conversation or create a new session:
* **Evaluate Context Pressure:** Account for cumulative token load from viewed reference source code, large schema files, and multi-step conversation transcripts.
* **Default to New Session on Major Checkpoints:** Because `project-info/` holds all durable state (Master Plan, ADRs, Specs, Completed Tasks), resetting context at task boundaries prevents context overflow, prompt drift, and degradation.
* **Output Session Continuity Statement:** Whenever a task is retired, output an explicit recommendation:
  * **If Context Pressure is High (or a major task finished):** Recommend creating a fresh conversation. Remind the user that all state is securely saved in `project-info/`, and provide the standard startup prompt for the new session.
  * **If Context Pressure is Low:** Confirm context headroom is ample and explicitly ask the user for confirmation before activating the next task.

---

## 5. Planning & Decomposition Protocol

When instructed to analyze, design, or plan:

1. **Analysis & Standards Gathering:**
* Read provided spec (if any) and consult the reference source code only when needed.
* Document domain concepts, constraints, and data models in `project-info/specs/<domain>.md`.
* Document architectural decisions and trade-offs in `project-info/adr/000X-<slug>.md`.
2. **Macro Plan Creation:**
* Write or update `project-info/plans/<plan-name>.md` using the **Plan File Template** below.
* Define strict phase boundaries and verification gates.
3. **Task Decomposition:**
* Break down immediate upcoming work into independent task files.
* Place generated task files into `project-info/tasks/backlog/<id>-<slug>.md`.
* Explicitly list required Knowledge Base docs and specs in each task's metadata.
* Only generate granular tasks for the current phase to prevent planning drift.

---

## 6. File Templates

### A. Task Template (`project-info/tasks/(active,backlog)/<id>-<slug>.md`)

```markdown
# [ID] Task Title

## Metadata
- **Owner:** <git-user-email> and Agent name (e.g., "an.duong@evolus.vn and Antigravity Agent")
- **Branch:** [Git branch]
- **Parent Plan:** [project-info/plans/target-plan.md]
- **Canonical KB Docs:** [Pointers to KB repo topics, MCP tools, or remote docs]
- **Local Specs & ADRs:** [project-info/specs/example.md, project-info/adr/0001-example.md]
- **Depends on:** [Task IDs, or –]
- **Status:** Backlog
- **Touches:** [Paths or globs the task may change, e.g. `crates/clifexp/src/ui/**`]
- **Builder:** auto
- **Reviewer:** auto

## Objective
[1-3 sentences defining the exact deliverable and target state.]

## Acceptance Criteria
- [ ] Verifiable Criterion 1 (Conforms to KB standards)
- [ ] Verifiable Criterion 2

## Implementation Steps
- [ ] Step 1 (Verify KB pattern via MCP/docs)
- [ ] Step 2 (Implement according to spec)

## Session Notes & Progress Ledger
### YYYY-MM-DD (Session 1)
- **Verified:** [Test/command output or physical checks]
- **KB Consulted:** [Docs/MCP resources used]
- **Changes:** [Files modified or material cut]
- **Next:** [Exact next action]
```

### B. Plan File Template (`project-info/plans/<slug>.md`)

```markdown
# Plan: [System / Initiative Name]

## 1. Scope & References
- **Owner:** <git-user-email> and Agent name (e.g., "an.duong@evolus.vn and Antigravity Agent")
- **Objective:** [Macro deliverable]
- **Boundaries:** [Explicit exclusions]
- **Knowledge Base References:** [Applicable KB standards and architectural patterns]
- **Associated Specs:** [project-info/specs/...]
- **Associated ADRs:** [project-info/adr/...]

## 2. Dependency Graph & Critical Path
- Phase 1 must complete before Phase 2.
- Hard Verification Gates between phases.

## 3. Work Breakdown Structure (WBS)

### Phase 1: Foundation
- [ ] Task 001: Description (Spec: `specs/...`)
- [ ] Task 002: Description

### Phase 2: Implementation
- [ ] Task 010: Description

## 4. Phase Verification Gates
- **Phase 1 Exit Criteria:** [e.g., Test suite passing, dry-fit verified]
- **Phase 2 Exit Criteria:** [e.g., End-to-end integration complete]
```

---

## 7. Coding Rules

* **No Comments:** Write code only; do not add comments to code.

---

## 8. Working Rules (Task Execution Flow)

Follow this lifecycle for every task:

1. **Activate Task:** Move the task file from `project-info/tasks/backlog/` to `project-info/tasks/active/` and update its status/branch metadata.
2. **Implement Task:** Implement the task according to the referenced specs, ADRs, and Coding Rules.
3. **Verify & Commit:** Verify the code (compile/lint/checks; ask the user to run tests when test execution is prohibited) and commit the changes to the task branch.
4. **Complete Task:** Update the task checklist (`[x]`), append session notes, mark the task done in the parent plan, and move the task file from `project-info/tasks/active/` to `project-info/tasks/completed/`.
5. **Activate Next Task & Suggest Handoff:** Activate the next task in `project-info/tasks/active/` and output a suggested startup message to begin the next job. If the current session context is already long, recommend starting that next job in a fresh session using the suggested message.

---

## 9. Team Run

Tasks may also run through the team-run skill (`~/.claude/skills/team-run`, settings in `project-info/team.json`, procedure in its `references/run.md`). It takes precedence over §8 for the tasks it runs.

* **Roles:** this interactive session is the orchestrator: it keeps the plan, picks tasks, judges reviews, commits and merges into `dev/init_app`. A builder account writes the code in its own worktree (`../CliFExp-wt/<ID>`), changing only the task's Touches, and never commits or runs tests. A different reviewer account reviews the diff and also does the read-only prepare pass before the build.
* **Task fields:** a task runs only with Status `Backlog`, `Touches`, `Builder` and `Reviewer` (`auto` lets team-run pick, never the same account for both). Two more statuses are used: `Done, awaiting user review` and `Stopped`. A task moves to `completed/` only after the user signs it off.
* **Stop rule:** a builder that does not finish, a real review finding that needs the user, a red test the task caused, a diff outside Touches, an account limit or a design question the specs do not answer stops that task and queues its question for the user; other ready tasks go on.
* **Tests:** run by the orchestrator on `dev/init_app` after each merge, from `team.json` `testCommands` (fmt, clippy, test, dependency direction).
* **Local files:** `project-info/local.env` (accounts file path) and `project-info/tasks/runs/` stay out of git.

### Commits

* One English subject line only, no body and no co-author or attribution trailer: `git commit -m "<ID>: <subject>"`.
* Stage named paths only. Nothing is pushed by an agent.
