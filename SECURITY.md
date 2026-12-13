# Security policy

PhantomSkill's whole job is gating untrusted skill content, so reports
about the gate itself are especially welcome: a skill that should have
been quarantined but was routed or loaded, a checksum or extraction
bypass in `init`/the installers, an override or baseline path that
suppresses a hard rule, or anything that makes the MCP server load
content it should not.

## Reporting

Please use GitHub's private vulnerability reporting on this repository
(Security tab → "Report a vulnerability") instead of a public issue,
so a gate bypass is not published before it is fixed. Include the
skill or fixture that reproduces it if you can; a minimal `SKILL.md`
is ideal. Do not include credentials or private skill content you do
not have the right to share.

There is no bounty program. Fixes ship as patch releases; the release
notes will credit reporters who want to be named.

## What is not a vulnerability by itself

- A quarantined legitimate skill (false positive). That is expected
  gate behavior; open a regular issue with `phantomskill inspect`
  output instead.
- A skill that passes the static scan but is still malicious in ways
  static analysis cannot see. Passing is not a safety guarantee, as
  the README says — but a concrete pattern the gate claims to catch
  (concealment from the user, credential access plus transmission)
  slipping through *is* in scope.
