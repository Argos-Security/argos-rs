# Security policy

## Supported versions

The latest release on the default branch receives security fixes. Older
releases are supported on a best-effort basis; if you depend on one, say so in
your report and we will tell you whether a backport is possible.

## Reporting a vulnerability

Do not open a public issue for a security problem.

Email **support@argossecops.com** with the subject line
`SECURITY: <repository> - <short summary>`.

Include:

- the affected repository, version, or commit;
- the impact and the attack scenario;
- reproduction steps or a proof of concept;
- any suggested fix or mitigation you have in mind.

If you need an encrypted channel, say so in the first message and we will
arrange one before you send details.

## What to expect

- We acknowledge a report within 3 business days.
- We give an initial assessment within 10 business days.
- Critical fixes are targeted within 30 days. The actual timeline depends on
  complexity and on coordinating disclosure with you.
- We will credit you in the advisory if you want credit.

Please give us a reasonable window to fix the issue before publishing details.

## Scope

The Rust SDK and its framework middleware in this repository. The hosted Argos service and the detection engine are out of scope for this repository.

## Out of scope

- Findings that require a compromised developer machine, a leaked credential,
  or physical access.
- Reports generated solely by a scanner without a demonstrated impact.
- Denial of service caused only by sending an unbounded amount of traffic.
