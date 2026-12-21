# Architecture

```mermaid
flowchart TD
  A[RF input] --> B[MSi001 tuner]
  B --> C[MSi2500 ADC and bridge]
  C --> D[8051 firmware / USB EP0 and EP1]
  D --> E[WinUSB / libusb]
  E --> F[Service: StreamTransport]
  F --> G[Service: DSP and NotchBank]
  G --> H[Shared memory and semaphores]
  H --> I[SDRplay-compatible client API]
  I --> J[SDR application]
  K[FwDiag and ServiceDevice counters] -.-> D
  K -.-> F
```

The API library exposes the SDRplay-compatible 3.15 C ABI. A separate service owns USB, configures the tuner, receives packets and publishes processed I/Q samples through shared memory. The application handles demodulation, visualization and audio. The service and client can be built for different Windows architectures because IPC uses shared layouts and fixed-width types.

| Responsibility | Source location under `sources/openrsp-3.15.2-49-src/` |
|---|---|
| API client and callbacks | `src/client/` |
| Service lifecycle, enumeration and firmware loading | `src/service/` |
| USB transfers and ring access | `src/service/stream/` |
| RSP1/RSP1A/RSP1B protocols | `src/core/device/rsp1a/`, `rsp1b/`, `common/FwDiag.*` |
| DSP and runtime SIMD dispatch | `src/core/dsp/` |
| Shared-memory ABI | `src/core/ipc/` |
| USB firmware, SPI, packetizer | `firmware/src/` |

On the tested RSP1, EP1 delivers 1024-byte radio packets. A 16-byte header contains `sampleNum` and change indicators; the remaining 1008 bytes hold samples in one of the supported formats. ISO alt1 uses up to three packets per microframe and alt3 uses bulk. The service checks ISO completion status and offsets, parses the sample counter, performs DSP and sends I/Q to the client. Windows uses a baseline C++20 build with separate SSE2/AVX2 kernel implementations.

The firmware runs on the MSi2500 8051 and manages USB, the bridge and SPI tuner control. The `FwDiag` layer detects diagnostic firmware at initialization. The service heartbeat reads diagnostic counters every five seconds when supported; the stream also records input sample gaps.

## Local diagnostics and control

The enhanced service exposes a separate versioned named pipe for telemetry, logs, configuration and diagnostic hardware operations. The original SDRplay API and its shared-memory stream path continue to carry standard receive operations. The new Rust workspace provides background workers, a backend, domain models and a bilingual desktop UI. It discovers service capabilities at handshake and firmware features at runtime.

See [Diag/Control IPC](diag-control.md) for wire contracts, access policy, lease ownership and experimental profiles.
