# [T132] CUPS printing must never print twice and must never imply encryption it does not provide

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Sonnet 5.5)
- **Branch:** dev/desktop-shell-v1.1
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (Phase 6.6: PDF Page View & Printing)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: RFC 8010/8011 (Create-Job, Send-Document, Get-Job-Attributes, Cancel-Job)
- **Local Specs & ADRs:** project-info/adr/0027 §4 (amended), project-info/adr/0028, project-info/specs/command-language.md,
  project-info/specs/ui-layout-and-state.md, project-info/INSTRUCTIONS.md
- **Depends on:** T130
- **Status:** Completed (2026-12-31, user approved)
- **Touches:** `crates/clifexp-platform/src/print.rs`, `crates/clifexp-platform/src/print_stub.rs`,
  `crates/clifexp-core/src/{print.rs,state/types.rs,state/update.rs}`, `crates/clifexp/src/os/print.rs`,
  `crates/clifexp/src/ui/dialogs.rs`, `project-info/{adr,specs,plans,tasks}/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
The CUPS fallback submits a job once (Create-Job, then one Send-Document, reconciled when the answer is unclear) and
refuses encrypted-looking configurations instead of sending plain text.

## Acceptance Criteria
- [x] Create-Job then one Send-Document; `Print-Job` is never sent; PDF read before the job is created; one
      `requesting-user-name` for every operation on the job
- [x] Failover to another endpoint only for the read-only `Get-Printers` probe; the endpoint that supplied the list is carried
      through `PrinterList` and `PrintJobOptions`; TCP addresses are retried only when connecting failed
- [x] Default sockets listed once (canonical path comparison)
- [x] Create-Job lost, refused or without a job-id: error, no document, no retry
- [x] Send-Document failure reconciled with Get-Job-Attributes / Cancel-Job in a bounded time; the document is never sent again
- [x] `PrintError::Uncertain` with the job number: "Job 42 may have printed. Check the queue before retrying"
- [x] No error after Create-Job is "no print service" or sets `print_availability` to an error; HTTP errors show their status
      also when listing
- [x] Refused before any connection: `ipps://`, `https://`, port 443, `CUPS_ENCRYPTION=Required|Always` on non-loopback TCP;
      unparseable `CUPS_SERVER` is an error naming `CUPS_SERVER`; the reason reaches availability, printer list and `:print`
- [x] "not encrypted" next to a non-loopback TCP host in the TUI confirmation and the desktop dialog
- [x] Review round 1: a success reply for a canceled or aborted job is not "submitted"; "Not printed" only with zero documents
      (or `job-incoming` on a canceled/aborted job), otherwise Uncertain; Get-Job-Attributes again after a successful
      Cancel-Job; non-UTF-8 `CUPS_SERVER` / `CUPS_ENCRYPTION` are errors, not unset
- [x] ADR 0028 added (0027 untouched); specs updated; plan line added (unticked); task not moved to completed

## Implementation Steps
- [x] Reproduce the duplicate with a failing test on the old code
- [x] Local IPP stub server (TCP and Unix socket) recording requests and counting documents
- [x] Typed transport errors, injectable timeouts (`PrintTimeouts`), `CupsServer::resolve` taking the values as arguments
- [x] Create-Job / Send-Document / reconcile in `CupsPrintClient::print_via_cups`
- [x] Carry the endpoint through core state, the TUI confirmation and the desktop dialog
- [x] Tests, ADR, specs, plan, gates

## Session Notes & Progress Ledger
### 2026-12-31 (Session 1)
- **Verified:**
  - Duplicate bug proven first: a stub test (two endpoints, first one reads the Print-Job and drops the connection) run against the
    unchanged client failed with `assertion left == right failed: left: 2, right: 1` (the PDF reached both endpoints). That
    test was then replaced by `lost_or_refused_create_job_sends_no_document_and_never_retries` and
    `failed_send_document_reconciles_and_the_document_is_received_once`.
  - A deliberate mutation (job-state 5 no longer "accepted") made 3 platform tests fail, then was reverted.
  - `cargo fmt --all --check`: clean. `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`: clean
    (one `map_unwrap_or` lint fixed on the way).
  - `cargo test --workspace --all-features --locked`: exit 0, 897 passed, 0 failed, 1 ignored (the ignored test is not a T132 test).
  - `scripts/check-dep-direction.sh`: `dependency direction ok (adr/0002, adr/0020)`. `python3 -I scripts/check-links.py`:
    `12 links in 5 files, 2 external (not fetched): ok`.
  - Platform tests (22 in `print::tests`): `success_creates_the_job_then_sends_the_document_once`,
    `printing_without_a_carried_endpoint_probes_read_only_first`, `lost_or_refused_create_job_sends_no_document_and_never_retries`
    (hang, drop, HTTP 403, IPP error, no job-id), `failed_send_document_reconciles_and_the_document_is_received_once`
    (timeout, drop, HTTP 403 × accepted, incoming + cancel ok, incoming + cancel fails, aborted, no answer: exactly one
    document in total, nothing reaches the second endpoint), `ipp_error_on_send_document_cancels_the_job_and_shows_the_reason`,
    `job_goes_to_the_endpoint_that_supplied_the_list`, `carried_endpoint_gets_no_failover_when_it_is_the_second_choice`,
    `listing_shows_the_real_http_status_and_connection_failure_means_no_print_service`,
    `two_paths_to_one_socket_become_one_endpoint_and_a_unix_socket_serves_the_list`, `refused_address_forms_never_open_a_connection`
    (listener receives nothing), `address_and_encryption_values_are_refused_or_allowed_by_a_pure_function`,
    `encryption_demand_on_a_non_loopback_tcp_target_opens_no_connection`, `loopback_with_encryption_demanded_still_connects`,
    `unparseable_cups_server_is_an_error_naming_the_variable_and_never_the_local_default`, plus encoding, parsing, labelling and
    classification tests.
  - Core and desktop tests: `uncertain_and_failed_prints_keep_print_available_and_show_the_message`,
    `refused_cups_configuration_reaches_the_user_instead_of_no_print_service`,
    `tui_confirmation_and_desktop_dialog_say_not_encrypted_and_carry_the_endpoint`, `print_dialog_subtitle_shows_not_encrypted_next_to_a_remote_host`.
  - Generated docs (`docs/reference-*.md`, help snapshot) do not mention CUPS behaviour, so none changed; the full test run
    includes their snapshot tests.
- **KB Consulted:** project-info/adr/0027, adr/0026, adr/0025, project-info/tasks/completed/T130-pdf-printing.md.
- **Changes:**
  - `crates/clifexp-platform/src/print.rs`: Create-Job / Send-Document / Get-Job-Attributes / Cancel-Job, reconcile, `Uncertain`,
    `PrintTimeouts`, `CupsServer::resolve` and strict `parse`, `from_values`, typed transport errors with real HTTP status,
    carried `endpoint` on `PrinterList` and `PrintJobOptions`, `display_host` adds ", not encrypted" for remote TCP,
    `PrintService::availability` now returns the reason as `String`.
  - `crates/clifexp-platform/src/print_stub.rs` (test only): local IPP stub over TCP and Unix sockets.
  - `crates/clifexp-core`: carried endpoint in the dialog state and TUI confirmation; `Uncertain` shown as is.
  - `crates/clifexp`: availability reason from the CUPS client when no portal; dialog subtitle function; endpoint in submitted options.
  - `project-info/adr/0028-cups-print-once-and-no-app-tls.md`, specs `command-language.md` and `ui-layout-and-state.md`, plan line.
### 2026-12-31 (Session 2, review corrections)
- **Facts given by the orchestrator (real isolated CUPS, Debian stable, dummy queue):** Create-Job without a document gives
  pending-held, job-incoming, 0 documents; Cancel-Job succeeds and leaves canceled, job-incoming, 0 documents; Send-Document to a
  canceled job still answers successful-ok with job-state canceled; a normal job answers Send-Document with pending and later
  reports 1 document, completed. The committed tests use stubs only.
- **Changes:** `reply_job_state_word` and `proves_not_printed` in `print.rs`; `reconcile` re-queries after Cancel-Job and only
  claims "Not printed" when proven; an aborted job with a document is Uncertain; `CupsServer::resolve_os` (takes `OsStr`, used by
  `from_env`) and `INVALID_CUPS_ENCRYPTION`; the stub now answers differently after a Cancel-Job; ADR 0028 updated.
- **Tests added (platform):** `success_reply_for_a_canceled_job_is_not_reported_as_submitted`,
  `aborted_job_with_a_document_received_is_uncertain_not_unprinted`, `document_arriving_between_the_query_and_the_cancel_is_uncertain`,
  `no_answer_to_the_query_after_the_cancel_is_uncertain`, `non_utf8_environment_values_are_errors_and_never_unset`; the reconcile
  matrix now expects Uncertain for an aborted job with a document. Each asserts the document is received once. Mutation check:
  claiming "Not printed" after the cancel without the second query made the between-query-and-cancel test fail.
- **Verification (this session):** `cargo fmt --all --check` clean; clippy `-D warnings` clean; `cargo test --workspace --all-features --locked` exit 0, 902 passed, 0 failed, 1 ignored; `check-dep-direction.sh` ok; `check-links.py` ok (12 links, 5 files).

- **Not covered / assumed:**
  - Nothing was sent to a physical printer. The orchestrator ran the client against an isolated real CUPS (Debian stable, dummy
    queue) through a fault-injecting proxy: 12 scenarios, the document sent at most once in each. That harness is not committed.
  - Static musl `clifexp-tui` (x86_64): 14,438,864 bytes, `check-static.sh --max-mb 15` ok.
  - `encryption_demand_on_a_non_loopback_tcp_target_opens_no_connection` needs a non-loopback local address and returns early
    without one; it ran its body here (a non-loopback address was found).
  - Port 443 cannot be bound by an unprivileged test, so the port-443 forms are checked by the pure function, and the "no
    connection" listener checks use `ipps://` and `https://` targets.
  - On the desktop, a portal failure that falls back to CUPS while the CUPS configuration is refused shows the refusal and marks
    print unavailable until restart (the portal itself is not retried).
  - `127.0.0.0/8` and `::1` count as loopback.
  - THIRD-PARTY-NOTICES.md is out of date; known and out of scope.
- **Closed (2026-12-31):** the user approved T132; moved to `project-info/tasks/completed/` and ticked in
  `project-info/plans/v1.1-desktop-shell.md`.
