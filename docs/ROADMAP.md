# Roadmap

- Localize remaining ISO transfer discontinuities and bulk sample-counter gaps, using service and firmware counters.
- Repeat long-duration tests on the latest worker-based notch implementation, and profile CPU usage at high active-notch counts.
- Characterize the new experimental profiles (14 MHz bandwidth, rates above 10 MS/s, packet formats and low-pass modes), including a sustained bulk zero-IF test near the 15.95 MS/s ceiling.
- Validate the new diagnostics channel and management panel on additional machines, original/service compatibility modes, and multiple receiver models.
- Review local IPC authorization and privileged file-path/configuration operations before recommending the enhanced service for multi-user systems.
- Improve firmware timing coverage, worst-case 8051 stack analysis and model-specific hardware tests.
- Expand service tests for diagnostic capability handling and USB transition cases.
- Validate other platforms and receiver models before describing them as supported by this fork.
- Validate cold firmware loading and the v0.1.1 installer using direct USB on physical Windows hosts, including normal signing enforcement and Secure Boot on x64. Investigate ISO behavior across USB forwarding bridges.

The core Windows targets and offline tests have a verified source-only build; [validation](validation.md) describes the checked configurations and remaining limits.
