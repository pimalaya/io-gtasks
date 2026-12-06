---
cairn: log
change: safe-resend
landed: 2026-12-06
---

# A write lost with a reused connection is not sent again

io-gtasks follows io-http's change of the same name (io-http `coroutine-v2` a9cc39d, its cairn/log/2026-12-06-safe-resend.md): the layer of `GtasksClientStd` sends a request lost with a reused connection again only when its method is safe (GET for this crate). A PUT or a DELETE lost that way is now written once and fails with the network error that lost it, which `GtasksClientError::http_send_error` finds, where it used to be resent and, its first attempt landed, to read a 412 (a guarded `tasks.update` or `tasks.delete`) or a 404 (a delete). The caller reads the task again before sending the write again. The lock moved from io-http 910c308 to a9cc39d.

**Spec.** client.md, the std client requirement: the resend covers the safe methods only, and a lost write fails with its network error, written once.

**Docs.** `GtasksSendError::is_precondition_failed`. The CHANGELOG `[Unreleased]` entry of the resend is amended in place. No test asserted a resend.
