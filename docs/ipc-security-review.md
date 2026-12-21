# Local IPC security review

| Finding | Remediation |
|---|---|
| Authenticated non-admin pipe clients could invoke privileged configuration and hardware actions | Ordinary authenticated clients receive L0 read access; elevated administrators receive L3. L1/L3 mutation actions require elevated administrator authentication. |
| Identity relied on a process selected by PID | Query the token associated with the actual pipe message; revert impersonation before service work. The panel verifies production pipe server PID against SCM. |
| Generic-write pipe permissions could grant pipe-instance creation | Restricted client rights; first-instance protection, local-only pipe and fail-closed security descriptor. |
| Other connections could access hardware held by another lease | Connection, slot and exact nonzero generation checks before raw hardware access; lease/unlock expiry and commands are coordinated. |
| Service file paths could be redirected to arbitrary privileged locations | Limit log names and notch configuration to protected service data paths; reject reparse points, unsafe ownership/ACLs, multiply linked files, device names, network paths and unexpected path forms. |
| Malformed frames, unbounded queued events and arithmetic on untrusted counts | Validate reserved fields and request IDs, cap queued frames/bytes, time out idle/handshake clients, reject oversized counts before allocation and EEPROM range wrap. |
| Elevated setup backup directories could be writable by ordinary users | Protected SYSTEM/Administrators backup directory and checks on restore. |

The fake-host named-pipe tests verify ordinary-user rejection, injected elevated authorization, two-client lease isolation, explicit generations and malformed log/configuration requests.

## Upgrade and remaining scope

Existing OpenRSP data directories may have user-writable ACLs or non-administrator owners. The updated service refuses to use them; built-in notch defaults remain available. Administrators should preserve existing configuration, move the unsafe directory aside and let the service create protected replacements before restoring configuration with trusted ownership and ACLs.

The SDRplay-compatible legacy IPC uses upstream world-accessible shared-memory objects and synchronization handles. Changing this requires a compatible redesign of that protocol. A hostile multi-user threat model has not been validated. The administrator-only experimental profile setter relies on the slot generation and stopped state because the legacy channel does not convey a trusted owner PID. The synchronous panel write path can wait on a stalled service; further client-side cancellation testing is outstanding.
