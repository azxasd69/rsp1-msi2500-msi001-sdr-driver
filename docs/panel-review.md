# RSP Service Panel review — December 2026

| Finding | Resolution |
|---|---|
| At 920 × 600, the Hardware page was hidden behind the status dock | Compact navigation and dock keep all six destinations, zoom and language visible |
| At 150% zoom, service action buttons overlapped the status row and paths extended beyond the card | Action and card headers wrap; long values wrap within their card |
| Form labels and action rows were clipped | Responsive fields, wrapping labels and adaptive action rows |
| Owner status, capabilities and lease wording were misleading | Corrected bilingual labels, capability mask and tooltips |
| Service actions could be triggered accidentally and permissions were inferred from state alone | Query actual SCM rights; confirm stopping or restarting a service |
| Panel startup attempted to rewrite the service log path | Removed both startup writes; retain explicit configuration |
| Debug GUI could show a console alongside the panel | Windows GUI subsystem in debug and release; self-test attaches only to an existing parent console if needed |
| Pipe client had overbroad access, no server PID check and x86 loading/layout assumptions | Restricted requested access, verify production pipe server PID, architecture-aware DLL loading and pointer-sized FFI checks |
| Stream information was buried below host and lease cards | Added live overview of RF center, configured sample rate, USB throughput, published blocks/s, gaps and resources; stream dynamics immediately below |
| History could mix successive sessions from the same slot | Reset on stream stop, generation change or counter regression; add USB byte rate and gap-sample delta |

The live overview uses read-only service snapshots without a device selection or exclusive lease. RF sample rate is the configured setting; USB throughput is measured from the change in queued bytes. Hardware controls remain available to authorized users. Missing data are displayed as unavailable.

The initial live review covered all six RU pages. The compact navigation was visually retested at 920 × 600 in RU, and the Service layout in EN at 150% zoom. The panel was also observed with a physical RSP1 bulk stream: status showed an active stream, occupied slot and USB alt 3 without acquiring the device. Read-only counters increased across a 30-second SDR++ observation and a 10-second test-stream observation. The final redesigned dashboard was visually inspected while a separate benchmark was streaming. It displayed 100 MHz RF, configured 2 MS/s, 16.5 MB/s USB throughput, approximately 3,976 published blocks/s, CPU and RAM, and live line charts. Both release panel PE files use the Windows GUI subsystem. Both architectures use native management-panel binaries and the same GUI source. See [validation](validation.md).

## v0.2.1 — full Monitoring page

The full previous page was inspected from the dashboard through the event list. The redesign includes five navigable sections: overview, receiver and slots, stream/USB/DSP, firmware, and events. Receiver configuration uses physical units, USB and DSP counters are grouped into compact rows, and explanations are available as tooltips. Firmware details deferred during an active stream and unavailable DSP profiling data are identified explicitly. Diagnostic lease controls remain available subject to service policy. Both x64 and i686 builds passed all 41 workspace tests per architecture, formatting and Clippy checks. The final visual pass was interrupted before completion. No installed service was replaced.
