# Security Policy

## Supported Versions

Only the latest published release line receives security updates:

| Version | Supported |
| :--- | :--- |
| `0.3.x` | Yes |
| `< 0.3.0` | No |

## Reporting a Vulnerability

Please do **not** open a public GitHub issue for security vulnerabilities.

Instead, report vulnerabilities privately via **GitHub Private Vulnerability Reporting** (`Security` tab → `Report a vulnerability`) at:
https://github.com/termitll/sbx-command-win/security/advisories/new

Please include:
- affected version and Windows 11 build number;
- clear reproduction steps or proof-of-concept;
- impact assessment (e.g., DLL loading, privilege handling, updater, parser, UI/path handling).

Diagnostic outputs collected via the app's **About** tab or `--probe-file` redact common environment values (`USERPROFILE`, `HOME`, `USERNAME`, `USERDOMAIN`, `COMPUTERNAME`), but please still review any file before attaching it.
