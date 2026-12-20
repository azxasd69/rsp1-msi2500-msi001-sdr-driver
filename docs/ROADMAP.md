# Roadmap

- Localize remaining ISO transfer discontinuities and bulk sample-counter gaps, using service and firmware counters.
- Repeat long-duration tests on the latest worker-based notch implementation, and profile CPU usage at high active-notch counts.
- Test additional sample rates, bandwidths, formats and raw register access using the MSi2500/MSi001 capabilities as a guide.
- Improve firmware timing coverage, worst-case 8051 stack analysis and model-specific hardware tests.
- Expand service tests for diagnostic capability handling and USB transition cases.
- Validate other platforms and receiver models before describing them as supported by this fork.
- Validate cold firmware loading and the v0.1.1 installer using direct USB on physical Windows hosts, including normal signing enforcement and Secure Boot on x64. Investigate ISO behavior across USB forwarding bridges.

The core Windows targets and offline tests have a verified source-only build; [validation](validation.md) describes the checked configurations and remaining limits.
