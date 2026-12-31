# ADR 0028: CUPS printing submits each job once, and the app never claims encryption it does not provide

- **Status:** Accepted (user-approved design, 2026-12-31)
- **Date:** 2026-12-31
- **Amends:** adr/0027 §4 (Printing, CUPS fallback). adr/0027 is append-only and stays as written; where this record and
  adr/0027 §4 differ, this record wins for the CUPS fallback.

## Context
T130 shipped the CUPS fallback as a single IPP `Print-Job` sent to the first endpoint that answered, with a retry on the
next endpoint after any error. Two defects were reproduced:

- **A. Duplicate prints.** The retry also ran after the document had been sent. A reply slower than 15 s or an HTTP error
  sent the PDF again, and `/run/cups/cups.sock` and `/var/run/cups/cups.sock` are usually the same socket. The failure was
  then reported as "no print service" and printing was disabled until restart.
- **B. False encryption.** `CUPS_SERVER` values with `ipps://` or `https://` were stripped to plain TCP, and an
  unparseable value silently selected the local default.

## Decision

### 1. Create-Job, then Send-Document once
- The job is made with `Create-Job` (0x0005: job name, copies, page-ranges, no document) and the PDF is sent with one
  `Send-Document` (0x0006: job-id, `document-format: application/pdf`, `last-document: true`). `Print-Job` is never used,
  not even as a fallback. The PDF is read before the job is created. Every operation on a job uses the same
  `requesting-user-name`.
- **Endpoints.** The default endpoints list each socket once (canonical paths are compared). Trying another endpoint is
  allowed only while looking for a server with the read-only `Get-Printers` request. The endpoint that returned the
  printer list travels through `PrinterList` and `PrintJobOptions` to the print call, which uses exactly that endpoint.
  Without a carried endpoint, a read-only probe chooses one first. For a TCP host with several addresses the next address
  is tried only when connecting failed, never after bytes were written.
- **Create-Job lost, refused or without a job-id:** an error, no document sent, no retry.
- **Send-Document** answered with IPP success: submitted, with the job number, unless the reply's job group says
  `canceled` or `aborted` (a reply without `job-state` still means submitted). Any other result (timeout, broken
  connection, HTTP error, unparseable reply, IPP error, or a success reply for a canceled or aborted job) is reconciled
  with `Get-Job-Attributes` (0x0009: `job-state`, `job-state-reasons`, `number-of-documents`) inside one bounded time
  (default 6 s):
  | Job state | Result |
  |---|---|
  | pending, processing, stopped, completed; held with a document received | submitted with the job number; if the server had answered with an explicit IPP error, that error wins: `Cancel-Job` (0x0008), then the rule below |
  | held with `job-incoming` or zero documents | `Cancel-Job`, then the rule below; if the cancel fails: uncertain |
  | canceled, aborted | "not printed" only if the rule below allows it, otherwise uncertain |
  | no usable answer, unknown state | uncertain |

  **When "Not printed" may be claimed:** only when the server reports zero documents for the job, or `job-incoming` on a
  canceled or aborted job. A canceled or aborted job with a document received may have printed some pages and is
  uncertain. After a successful `Cancel-Job` the job is queried again inside the same deadline, because the document may
  have arrived between the first query and the cancel; "Not printed" (with the original or server reason) is claimed only
  if the second answer allows it, otherwise (documents > 0, or no usable answer) the result is uncertain.
- **Uncertain** is its own `PrintError` variant with the job number: "Job 42 may have printed. Check the queue before
  retrying". The document is never sent again in any branch.
- No error after `Create-Job` was attempted is reported as "no print service" or sets the print availability to an
  error. HTTP errors show their status ("CUPS answered HTTP 403 Forbidden"), also when listing printers.

### 2. No TLS in the app
- Refused before any connection is opened: `ipps://`, `https://` (case-insensitive), port 443 in any form (also for
  loopback), and `CUPS_ENCRYPTION=Required` or `Always` (case-insensitive) when the endpoint is TCP and not loopback. A Unix
  socket or loopback TCP stays allowed with `CUPS_ENCRYPTION` set, because the data never leaves the machine.
  Message: "Encrypted CUPS connections are not supported. Add the printer to local CUPS instead."
- A non-empty `CUPS_SERVER` that cannot be parsed (including an unknown scheme or a value that is not valid UTF-8) is an
  error naming `CUPS_SERVER`, never the local default. A `CUPS_ENCRYPTION` that is not valid UTF-8 is not treated as
  unset: for a remote TCP server it is an error ("CUPS_ENCRYPTION is not valid text"); a Unix socket or loopback stays
  allowed. An unset or empty value still means the local default. Credentials in the value are never printed.
- The reason reaches the user through the availability probe, the printer list and `:print`. Desktop portal printing does
  not read `CUPS_SERVER` and keeps working when the CUPS configuration is refused.
- For a non-loopback TCP server the TUI confirmation and the desktop CUPS dialog show "not encrypted" next to the host.
- Encrypted queues belong to the local CUPS server: the user adds the printer there and CliFExp talks to it over the
  Unix socket or loopback.

## Alternatives
| Option | Why it was not chosen |
|---|---|
| Call `lp` | A child process (adr/0025, adr/0026), not available on a static musl TUI host, and no control over what is retried |
| Embed TLS in the client | A TLS stack and certificate handling in a binary that must stay static and under 15 MiB (adr/0011, adr/0019); the app would then own trust decisions that local CUPS already makes |
| Keep `Print-Job` and drop the failover only | The reply to one request still decides whether a job exists; with `Create-Job` the job number is known before the document leaves, so an unclear answer can be reconciled instead of guessed |

## Consequences
- A document body is written at most once per print. A lost reply can end as uncertain, which the user resolves in the
  queue; nothing prints twice.
- The wire protocol gains `Create-Job`, `Send-Document`, `Get-Job-Attributes` and `Cancel-Job`; no new dependency.
- CUPS servers that reject `Create-Job` without a document fail with the IPP status shown; there is no fallback.
- CUPS behaviour measured on a real, isolated CUPS (Debian stable, dummy queue):
  - `Create-Job` without a document gives `pending-held`, `job-incoming`, `number-of-documents` 0;
  - `Cancel-Job` on it succeeds, and afterwards the state is `canceled`, the reasons are still `job-incoming`, documents 0;
  - `Send-Document` to an already canceled job still answers `successful-ok`, with `job-state` canceled in the reply;
  - a normal job answers `Send-Document` with `job-state` pending, and later reports documents 1, `completed`.
- The client was run against the same isolated CUPS through a fault-injecting proxy (lost and late replies, HTTP 403, a body cut
  halfway, a job canceled before the document): the document was sent at most once in every case, and `Print-Job` never. A job
  canceled before the document arrives still stores it, so that case is reported as uncertain. The committed tests use stubs.
