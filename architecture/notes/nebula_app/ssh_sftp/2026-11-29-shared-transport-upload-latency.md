# Bound the upload queue on a shared SSH transport

## Status

Adopted for desktop SFTP file uploads.

## Context

The SSH Files sidebar and the interactive pane share an authenticated transport.
Each has its own SSH channel. The TCP stream preserves the order of bytes from
both, so shell input can wait behind an entire window of SFTP writes.
[Reported Windows 10 behavior](https://github.com/Kuddev/pebrel/issues/1088).

## Evidence

The SFTP client accepts 64 writes per file before it requires an acknowledgement
to free a slot. The old sender immediately supplied 32 KiB for every slot,
placing up to 2 MiB ahead of new input for one file. Directory uploads can have
four active files.

## Decision

Start each file with 16 KiB across its 64 slots. Once a further window has
been submitted, every slot from the preceding window has been acknowledged.
Use the preceding payload and the elapsed time to estimate the write rate.
Size later packets for the measured file-open round trip plus 75 ms of queued
data. Limit the round-trip estimate to two seconds and growth to a factor of
two per observation. Individual payloads range from 128 bytes to 32 KiB.
[Upload window](../../../../nebula_app/src/ssh_sftp/transfer/upload_window.rs).

## Rejected alternatives

A second transport can require another password, key confirmation or one-time
code at the target and its jump hosts. Permanently reducing the request window
would restrict fast links with long round trips. Yielding the uploader cannot
reorder bytes already handed to TCP.

## Consequences

Fast transfers can grow back to full packets. A slow link uses more SFTP requests
per byte. Local buffering, file publication, cancellation and authentication
keep their existing owners.

## Validation

On Linux, a rate-limited TCP relay connected an interactive SSH shell and SFTP
to an isolated OpenSSH server over one SSH connection. A protocol client sent
2,816,000 bytes with the old sender and then with the adaptive sizing rule.
At 400 KiB/s the old shell command replies took 5.182 and 1.667 seconds.
The adaptive run took 0.055, 0.077 and 0.077 seconds. Each reply arrived
during its upload and both remote files matched the source bytes. These
timings describe that fixture.

The codec regression checks the first 64 WRITE payloads and the complete remote
file. The window tests use fixed times to exercise both growth at high RTT and
contraction on a slower path. [Codec tests](../../../../nebula_app/src/ssh_sftp/transfer_io_tests.rs).

## Supersedes

None. Local read buffering still follows the
[buffered transfer decision](2026-10-23-buffered-local-transfer-io.md).

## Revisit when

The SFTP library exposes individual acknowledgement times or a way to limit
outstanding payload bytes across file handles.
