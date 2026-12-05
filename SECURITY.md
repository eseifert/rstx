# Security policy

rstx is meant to process untrusted documents safely. We treat the following as security issues:

- a panic, crash, hang or unbounded memory use caused by any input;
- memory unsafety in the C ABI (`librstx`) when it is used as documented;
- file or network access that the host application did not allow (for example through `include`, `raw` or `csv-table`);
- HTML output that can execute script, unless the host enabled `raw` HTML.

## Reporting a vulnerability

Please **do not open a public issue**. Use GitHub's [private vulnerability reporting](https://docs.github.com/en/code-security/security-advisories/guidance-on-reporting-and-writing-information-about-vulnerabilities/privately-reporting-a-security-vulnerability) on this repository ("Security" tab → "Report a vulnerability"). Include the input that triggers the problem and the rstx version or commit.

We aim to acknowledge reports within 7 days and to publish a fix and an advisory within 90 days. We will credit you unless you prefer otherwise.

## Supported versions

Before 1.0, only the latest release gets security fixes.
