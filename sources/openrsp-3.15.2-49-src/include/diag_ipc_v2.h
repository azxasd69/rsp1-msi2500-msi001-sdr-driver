/* SPDX-License-Identifier: GPL-3.0-or-later */
/* OpenRSP Diag/Control IPC v2 — wire contract (OpenRSP Diag Protocol 1.1).
 * See docs/diag-ipc-v2.md. POD only, little-endian, no pointers. */
#ifndef OPENRSP_DIAG_IPC_V2_H
#define OPENRSP_DIAG_IPC_V2_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define DIAG_IPC_MAGIC 0x4F525332u /* "ORS2" */
#define DIAG_IPC_VERSION_MAJOR 1u
#define DIAG_IPC_VERSION_MINOR 1u
#define DIAG_IPC_HEADER_SIZE 32u
#define DIAG_IPC_MAX_PAYLOAD (1u << 20)
/* Payload limit advertised by the service in Welcome (pipe/response buffer sizing). */
#define DIAG_IPC_SERVER_MAX_PAYLOAD (64u * 1024u)
#define DIAG_IPC_MAX_SLOTS 16u
#define DIAG_IPC_SERIAL_LEN 64u
#define DIAG_IPC_LOG_TEXT_LEN 256u
#define DIAG_IPC_MAX_LOG_RECORDS 64u
#define DIAG_IPC_MAX_AUDIT_RECORDS 32u
#define DIAG_IPC_MAX_EEPROM 64u
#define DIAG_IPC_MAX_BATCH 7u
#define DIAG_IPC_MAX_NOTCH_LINES 1024u
#define DIAG_IPC_SLOT_NONE 0xFFFFu

/* diag_config_apply_request_t.flags */
#define DIAG_CONFIG_FLAG_DRY_RUN 0x00000001u          /* только проверка (без записи и применения) */
#define DIAG_CONFIG_FLAG_RESTORE_DEFAULTS 0x00000002u /* встроенный notch-конфиг вместо переданных линий */
#define DIAG_CONFIG_LOG_LEVEL_KEEP 0xFFu              /* log_level не менять */

#define DIAG_IPC_PIPE_NAME_W L"\\\\.\\pipe\\OpenRSP.Control.v1"

/* device snapshot sections_mask bits */
#define DIAG_SNAP_SECTION_PARAMS 0x00000001u
#define DIAG_SNAP_SECTION_DEVICE_STATS 0x00000002u
#define DIAG_SNAP_SECTION_TRANSPORT_STATS 0x00000004u
#define DIAG_SNAP_SECTION_DSP_TIMING 0x00000008u
#define DIAG_SNAP_SECTION_FWDIAG 0x00000010u
#define DIAG_SNAP_SECTION_NOTCH 0x00000020u
#define DIAG_SNAP_SECTION_OVERLOAD 0x00000040u

/* slot_info owner_kind */
#define DIAG_OWNER_NONE 0u
#define DIAG_OWNER_LEGACY 1u
#define DIAG_OWNER_DIAG_LEASE 2u

/* service_snapshot service_state */
#define DIAG_SERVICE_STARTING 0u
#define DIAG_SERVICE_RUNNING 1u
#define DIAG_SERVICE_STOPPING 2u

/* event topics (bit i = topic i in subscribe_request.topics_mask) */
enum diag_event_topic {
    DIAG_TOPIC_SERVICE_STATE = 0,
    DIAG_TOPIC_SLOT_STATE = 1,
    DIAG_TOPIC_DEVICE_STATE = 2,
    DIAG_TOPIC_ALERT = 3,
    DIAG_TOPIC_FIRMWARE_STATE = 4,
    DIAG_TOPIC_POLICY = 5,
    DIAG_TOPIC_LOG_APPEND = 6,
    DIAG_TOPIC_COUNT = 7
};

/* event severity */
enum diag_event_severity {
    DIAG_SEV_INFO = 0,
    DIAG_SEV_WARNING = 1,
    DIAG_SEV_ERROR = 2
};

/* event_record.flags bits */
#define DIAG_EVENT_FLAG_DROPPED 0x00000001u /* events were dropped since the previous event */
/* diag_error_detail_t.detail: for GENERATION_MISMATCH carries the current slot generation;
 * for other errors the status code. */

enum diag_msg_type {
    DIAG_MSG_REQUEST = 1,
    DIAG_MSG_RESPONSE = 2,
    DIAG_MSG_EVENT = 3
};

enum diag_status {
    DIAG_OK = 0,
    DIAG_INVALID_REQUEST = 1,
    DIAG_PROTOCOL_ERROR = 2,
    DIAG_UNSUPPORTED_OPCODE = 3,
    DIAG_UNSUPPORTED_VERSION = 4,
    DIAG_NOT_FOUND = 5,
    DIAG_BUSY = 6,
    DIAG_NOT_OWNER = 7,
    DIAG_STREAM_ACTIVE = 8,
    DIAG_FEATURE_UNSUPPORTED = 9,
    DIAG_POLICY_DENIED = 10,
    DIAG_ELEVATION_REQUIRED = 11,
    DIAG_UNLOCK_REQUIRED = 12,
    DIAG_UNLOCK_EXPIRED = 13,
    DIAG_TIMEOUT = 14,
    DIAG_IO_ERROR = 15,
    DIAG_FIRMWARE_ERROR = 16,
    DIAG_LIMIT_EXCEEDED = 17,
    DIAG_GENERATION_MISMATCH = 18,
    DIAG_CANCELLED = 19,
    DIAG_INTERNAL_ERROR = 20
};

enum diag_opcode {
    DIAG_OP_HELLO = 0x0001,
    DIAG_OP_GET_SERVICE_SNAPSHOT = 0x0002,
    DIAG_OP_GET_SLOTS = 0x0003,
    DIAG_OP_GET_DEVICE_SNAPSHOT = 0x0004,
    DIAG_OP_GET_LOG_RING = 0x0005,
    DIAG_OP_SUBSCRIBE = 0x0006,
    DIAG_OP_UNSUBSCRIBE = 0x0007,
    DIAG_OP_GET_CONFIG_SNAPSHOT = 0x0008,
    DIAG_OP_GET_POLICY_INFO = 0x0009,
    DIAG_OP_GET_AUDIT_TAIL = 0x000A,
    DIAG_OP_GET_NOTCH_CONFIG = 0x000B,
    DIAG_OP_SET_LOG_LEVEL = 0x0010,
    DIAG_OP_RELOAD_NOTCH_CONFIG = 0x0011,
    DIAG_OP_CLEAR_LOG_RING = 0x0012,
    DIAG_OP_APPLY_CONFIG = 0x0013,
    DIAG_OP_SET_LOG_FILE_PATH = 0x0014,
    DIAG_OP_ACQUIRE_EXCLUSIVE_LEASE = 0x0020,
    DIAG_OP_RELEASE_EXCLUSIVE_LEASE = 0x0021,
    DIAG_OP_FWDIAG_LOG_GET = 0x0030,
    DIAG_OP_FWDIAG_LOG_CLEAR = 0x0031,
    DIAG_OP_FWDIAG_SELFTEST = 0x0032,
    DIAG_OP_FWDIAG_UNLOCK = 0x0033,
    DIAG_OP_FWDIAG_LOCK = 0x0034,
    DIAG_OP_GET_EXPERIMENTAL = 0x0035,
    DIAG_OP_SET_EXPERIMENTAL = 0x0036,
    DIAG_OP_WREG = 0x0040,
    DIAG_OP_RDREG = 0x0041,
    DIAG_OP_BATCH_WREG = 0x0042,
    DIAG_OP_SPI_TUNER = 0x0043,
    DIAG_OP_EEPROM_READ = 0x0050,
    DIAG_OP_EEPROM_WRITE = 0x0051,
    DIAG_OP_REBOOT_TO_LOADER = 0x0052,
    DIAG_OP_EVT_SERVICE_STATE = 0x8001,
    DIAG_OP_EVT_SLOT_STATE = 0x8002,
    DIAG_OP_EVT_DEVICE_STATE = 0x8003,
    DIAG_OP_EVT_ALERT = 0x8004,
    DIAG_OP_EVT_FIRMWARE_STATE = 0x8005,
    DIAG_OP_EVT_POLICY = 0x8006,
    DIAG_OP_EVT_LOG_APPEND = 0x8007
};

enum diag_cap_bit {
    DIAG_CAP_SERVICE_V2 = 0,
    DIAG_CAP_SERVICE_SNAPSHOTS = 1,
    DIAG_CAP_SLOT_TABLE = 2,
    DIAG_CAP_DEVICE_STATS = 3,
    DIAG_CAP_TRANSPORT_STATS = 4,
    DIAG_CAP_DSP_STAGE_TIMING = 5,
    DIAG_CAP_FWDIAG_BASIC = 6,
    DIAG_CAP_FWDIAG_LOG = 7,
    DIAG_CAP_FWDIAG_SELFTEST = 8,
    DIAG_CAP_FWDIAG_BATCH = 9,
    DIAG_CAP_FWDIAG_EEPROM_WRITE = 10,
    DIAG_CAP_RAW_REGISTERS = 11,
    DIAG_CAP_NOTCH_STATUS = 12,
    DIAG_CAP_NOTCH_RELOAD = 13,
    DIAG_CAP_LOG_RING = 14,
    DIAG_CAP_EVENTS = 15,
    DIAG_CAP_CONFIG_SNAPSHOT = 16,
    DIAG_CAP_PRIVILEGED_POLICY = 17,
    DIAG_CAP_EXCLUSIVE_LEASE = 18,
    DIAG_CAP_AUDIT_TAIL = 19,
    DIAG_CAP_EXTENDED_EXPERIMENTAL = 20,
    DIAG_CAP_CONFIG_APPLY = 21,
    DIAG_CAP_LOG_FILE_PATH = 22,
    DIAG_CAP_EXTENDED_FS_OVER12 = 23,
    DIAG_CAP_OVERLOAD_DIAG = 24
};

#define DIAG_CAP_MASK(b) (1ull << (b))

enum diag_auth_bit {
    DIAG_AUTH_AUTHENTICATED = 1,
    DIAG_AUTH_ELEVATED = 2,
    DIAG_AUTH_INTERACTIVE = 4
};

typedef struct diag_frame_header {
    uint32_t magic;
    uint16_t proto_major;
    uint16_t proto_minor;
    uint16_t msg_type;
    uint16_t flags;
    uint16_t opcode;
    uint16_t status;
    uint64_t request_id;
    uint32_t payload_len;
    uint32_t reserved;
} diag_frame_header_t;

typedef struct diag_error_detail {
    uint32_t os_code;
    uint32_t detail;
    char message[128];
} diag_error_detail_t;

typedef struct diag_hello_request {
    char client_name[32];
    char client_version[32];
    uint16_t proto_major;
    uint16_t proto_minor;
    uint64_t desired_features;
    uint32_t flags;
    uint32_t reserved;
} diag_hello_request_t;

typedef struct diag_welcome_response {
    uint16_t proto_major;
    uint16_t proto_minor;
    char service_version[32];
    uint32_t api_version_bits;
    uint64_t service_caps;
    uint32_t max_payload;
    uint16_t max_inflight;
    uint32_t client_pid;
    uint32_t auth;
    uint8_t policy_level;
    uint8_t reserved[3];
    uint32_t flags;
} diag_welcome_response_t;

typedef struct diag_service_snapshot {
    uint8_t service_state;
    uint8_t reserved[3];
    uint32_t pid;
    uint64_t uptime_ms;
    uint32_t api_version_bits;
    char build_tag[32];
    uint64_t config_epoch;
    uint64_t log_seq_first;
    uint64_t log_seq_last;
    uint16_t slot_count;
    uint16_t reserved2;
    uint32_t flags;
    uint64_t caps;
    uint64_t ts_wall_ms;
    uint64_t ts_mono_ns;
} diag_service_snapshot_t;

typedef struct diag_slot_info {
    uint16_t slot_id;
    uint8_t present;
    uint8_t dev_avail;
    uint8_t hw_ver;
    uint8_t tuner_in_use;
    uint8_t rsp_duo_mode;
    uint8_t selected;
    uint8_t owner_kind;
    uint8_t stream_state;
    uint32_t lease_id;
    uint32_t generation;
    uint32_t owner_pid;
    uint32_t flags;
    uint8_t bus;
    uint8_t port;
    uint8_t reserved2[2];
    char serial[DIAG_IPC_SERIAL_LEN];
} diag_slot_info_t;

/* diag_device_params_summary_t.flags */
#define DIAG_PARAMS_FLAG_EXTENDED 0x00000001u
/* diag_device_params_summary_t.ext_flags */
#define DIAG_PARAMS_EXT_DC_ENABLE 0x01u
#define DIAG_PARAMS_EXT_IQ_ENABLE 0x02u

typedef struct diag_device_params_summary {
    uint8_t valid;
    uint8_t reserved[3];
    uint32_t flags;
    double rf_hz;
    double fs_hz;
    uint32_t bw_type;
    uint32_t if_type;
    int32_t gain_gr_db;
    uint8_t lna_state;
    uint8_t agc_mode;
    uint8_t lo_mode;
    uint8_t ext_flags;
    uint16_t decimation;
    uint16_t adsb_mode;
    uint32_t tuner;
    float ppm;
} diag_device_params_summary_t;

typedef struct diag_device_stats {
    uint64_t blocks;
    uint64_t published;
    uint64_t dropped;
    uint64_t read_errors;
    uint64_t discarded;
    uint64_t agc_writes;
    uint64_t header_only;
    uint64_t hdr_blocks;
    uint64_t hdr_dsp_resets;
    uint64_t gap_blocks;
    uint64_t header_gaps;
    uint64_t last_gap;
    uint64_t gap_samples;
    uint64_t max_gap_samples;
    uint8_t fw_diag_valid;
    uint8_t fw_variant;
    uint16_t fw_features;
    uint16_t fw_bcd_device;
    uint16_t reserved;
    uint64_t fw_polls;
    uint64_t fw_poll_errors;
    uint8_t fw_last_error;
    uint8_t fw_spi_timeout;
    uint8_t fw_ep0_stall;
    uint8_t fw_unknown_req;
    uint8_t fw_eeprom_err;
    uint8_t fw_flags;
    uint8_t fw_ep1_txcsr;
    uint8_t fw_ep1_underrun;
    uint8_t fw_reset;
    uint8_t fw_suspend;
    uint8_t fw_resume;
    uint8_t reserved2;
} diag_device_stats_t;

typedef struct diag_transport_stats {
    uint64_t submits;
    uint64_t completions;
    uint64_t retired;
    uint64_t iso_packets_with_data;
    uint64_t bytes_queued;
    uint64_t bytes_dropped;
    uint64_t overflows;
    uint64_t realignments;
    uint64_t iso_packets;
    uint64_t iso_empty;
    uint64_t iso_short;
    uint64_t iso_unaligned;
    uint64_t iso_errors;
    uint64_t iso_bytes_skipped;
    uint64_t status_counts[8];
    int32_t max_in_flight;
    uint32_t reserved;
} diag_transport_stats_t;

#define DIAG_DSP_STAGE_COUNT 6u
typedef struct diag_dsp_stage_times {
    uint64_t ns[DIAG_DSP_STAGE_COUNT];
    uint64_t blocks;
} diag_dsp_stage_times_t;

typedef struct diag_fwdiag_info {
    uint8_t valid;
    uint8_t variant;
    uint8_t proto;
    uint8_t reserved;
    uint16_t features;
    uint16_t batch_addr;
    uint8_t batch_max;
    uint8_t log_entries;
    uint8_t log_total;
    uint8_t reserved2;
    uint16_t bcd_device;
    uint16_t reserved3;
} diag_fwdiag_info_t;

typedef struct diag_fwdiag_status {
    uint8_t br_status;
    uint8_t br_straps;
    uint8_t br_spirx;
    uint8_t gpio_shadow[4];
    uint8_t adcpll_shadow[4];
    uint8_t usb_flags;
    uint8_t cur_alt;
    uint8_t cur_config;
    uint8_t ep0_state;
    uint8_t ep0_src;
    uint8_t self_test;
    uint8_t last_error;
    uint8_t reserved[2];
} diag_fwdiag_status_t;

typedef struct diag_fwdiag_stats {
    uint32_t ticks;
    uint16_t ep0_setup;
    uint16_t vendor_req;
    uint16_t std_req;
    uint8_t reset;
    uint8_t suspend;
    uint8_t resume;
    uint8_t spi_timeout;
    uint8_t ep0_stall;
    uint8_t unknown_req;
    uint8_t eeprom_err;
    uint8_t last_error;
    uint8_t self_test;
    uint8_t flags;
    uint16_t max_usb_isr;
    uint8_t ep1_txcsr;
    uint8_t ep1_underrun;
    uint8_t reserved[2];
} diag_fwdiag_stats_t;

typedef struct diag_fwdiag_log_entry {
    uint8_t type;
    uint8_t code;
    uint16_t arg;
    uint16_t ticks;
    uint16_t reserved;
} diag_fwdiag_log_entry_t;

typedef struct diag_fwdiag_log {
    uint8_t head;
    uint8_t count;
    uint8_t reserved[2];
    diag_fwdiag_log_entry_t entries[5];
} diag_fwdiag_log_t;

typedef struct diag_notch_status {
    uint8_t enabled;
    uint8_t reserved[7];
    double bandwidth_hz;
    uint32_t offsets_count;
    uint32_t rf_count;
    uint64_t epoch;
} diag_notch_status_t;

/* diag_overload_stats_t.state (dsp::agc::OverloadState) */
#define DIAG_OVERLOAD_STATE_NORMAL 0u
#define DIAG_OVERLOAD_STATE_HIGH_INPUT 1u
#define DIAG_OVERLOAD_STATE_ADC_CLIP 2u
#define DIAG_OVERLOAD_STATE_FRONT_END 3u

/* diag_overload_stats_t.flags */
#define DIAG_OVERLOAD_FLAG_AGC_ENABLED 0x00000001u
#define DIAG_OVERLOAD_FLAG_GAIN_AT_LIMIT 0x00000002u
#define DIAG_OVERLOAD_FLAG_LNA_AT_MAX 0x00000004u
#define DIAG_OVERLOAD_FLAG_CLIPPING 0x00000008u
#define DIAG_OVERLOAD_FLAG_VALID 0x00000010u

/* Overload diagnostics (section 0x40, capability bit 24). Levels in 0.1 dBFS;
 * DIAG_OVERLOAD_DB_X10_INVALID (-2000) marks an unavailable value. */
typedef struct diag_overload_stats {
    uint8_t state;
    uint8_t lna_state;
    uint8_t lna_max;
    uint8_t agc_mode;
    uint32_t flags;
    int32_t rms_dbfs_x10;
    int32_t peak_dbfs_x10;
    int32_t gain_gr_db;
    int32_t min_gr_db;
    int32_t max_rms_dbfs_x10;
    uint32_t transitions;
    uint64_t clip_samples;
    uint64_t clip_blocks;
    uint64_t overload_blocks;
    uint64_t high_input_blocks;
    uint64_t blocks;
    uint64_t last_change_ms;
} diag_overload_stats_t;

#define DIAG_OVERLOAD_DB_X10_INVALID (-2000)

typedef struct diag_device_snapshot {
    uint16_t slot_id;
    uint8_t hw_ver;
    uint8_t state;
    uint16_t flags;
    uint16_t reserved;
    uint32_t generation;
    uint32_t sections_mask;
    uint32_t lease_id;
    uint32_t unlock_active;
    uint64_t ts_wall_ms;
    uint64_t ts_mono_ns;
    char serial[DIAG_IPC_SERIAL_LEN];
    uint8_t streaming;
    uint8_t suspended;
    uint8_t alt;
    uint8_t stream_mode;
    uint64_t reserved2;
    diag_device_params_summary_t params;
    diag_device_stats_t dstats;
    diag_transport_stats_t tstats;
    diag_dsp_stage_times_t dsp_timing;
    diag_fwdiag_info_t fw_info;
    diag_fwdiag_status_t fw_status;
    diag_fwdiag_stats_t fw_stats;
    diag_fwdiag_log_t fw_log;
    diag_notch_status_t notch;
    diag_overload_stats_t overload;
} diag_device_snapshot_t;

typedef struct diag_log_record {
    uint64_t seq;
    uint64_t ts_mono_ns;
    uint64_t ts_wall_ms;
    uint8_t level;
    uint16_t component;
    uint16_t slot_id;
    uint32_t event_code;
    uint16_t flags;
    uint16_t text_len;
    char text[DIAG_IPC_LOG_TEXT_LEN];
} diag_log_record_t;

typedef struct diag_log_ring_request {
    uint64_t after_seq;
    uint16_t max_records;
    uint8_t min_level;
    uint8_t reserved;
    uint32_t component_mask;
    uint16_t slot_filter;
    uint16_t reserved2;
} diag_log_ring_request_t;

typedef struct diag_log_ring_response {
    uint64_t next_seq;
    uint64_t first_seq;
    uint64_t last_seq;
    uint32_t dropped;
    uint16_t count;
    uint16_t reserved;
    diag_log_record_t records[DIAG_IPC_MAX_LOG_RECORDS];
} diag_log_ring_response_t;

typedef struct diag_event_record {
    uint64_t seq;
    uint64_t ts_mono_ns;
    uint16_t topic;
    uint8_t severity;
    uint8_t reserved;
    uint16_t slot_id;
    uint16_t reserved2;
    uint32_t generation;
    uint32_t code;
    uint32_t flags;
    uint8_t payload[64];
} diag_event_record_t;

typedef struct diag_subscribe_request {
    uint32_t topics_mask;
    uint16_t slot_filter;
    uint8_t min_level;
    uint8_t reserved;
    uint16_t max_rate_hz;
    uint16_t reserved2;
} diag_subscribe_request_t;

typedef struct diag_subscribe_response {
    uint32_t subscription_id;
    uint32_t reserved;
} diag_subscribe_response_t;

typedef struct diag_unsubscribe_request {
    uint32_t subscription_id;
    uint32_t reserved;
} diag_unsubscribe_request_t;

typedef struct diag_set_log_level_request {
    uint8_t level;
    uint8_t reserved;
    uint16_t component;
    uint16_t slot_id;
    uint16_t reserved2;
} diag_set_log_level_request_t;

typedef struct diag_set_log_level_response {
    uint8_t applied_level;
    uint8_t reserved;
    uint16_t slot_id;
} diag_set_log_level_response_t;

typedef struct diag_clear_log_request {
    uint8_t scope; /* 0 = service ring, 1 = slot/device */
    uint8_t reserved;
    uint16_t slot_id; /* scope == 1: device slot; otherwise SLOT_NONE */
} diag_clear_log_request_t;

typedef struct diag_reload_notch_response {
    uint64_t epoch;
    double bandwidth_hz;
    uint32_t lines;
    uint8_t enabled;
    uint8_t reserved[3];
} diag_reload_notch_response_t;

/* GetNotchConfig (L0): за заголовком идут offsets_count double (offset_hz), затем rf_count double (rf_hz). */
typedef struct diag_notch_config {
    uint8_t enabled;
    uint8_t reserved[3];
    double bandwidth_hz;
    uint32_t offsets_count;
    uint32_t rf_count;
    uint64_t epoch;
} diag_notch_config_t;

/* ApplyConfig (L1): за заголовком идут offsets_count double, затем rf_count double (если флаг
 * RESTORE_DEFAULTS не задан; при нём оба счётчика обязаны быть 0). */
typedef struct diag_config_apply_request {
    uint32_t flags; /* DIAG_CONFIG_FLAG_* */
    uint8_t log_level; /* 0..4 или DIAG_CONFIG_LOG_LEVEL_KEEP */
    uint8_t notch_enabled;
    uint16_t reserved;
    double notch_bandwidth_hz;
    uint16_t offsets_count;
    uint16_t rf_count;
} diag_config_apply_request_t;

typedef struct diag_config_apply_response {
    uint64_t epoch; /* epoch после применения (при dry-run — текущий) */
    uint8_t applied; /* 1 = файл записан и конфигурация применена; 0 = dry-run */
    uint8_t notch_enabled;
    uint8_t log_level; /* действующий уровень после операции (или планируемый при dry-run) */
    uint8_t reserved;
    uint32_t lines;
    double bandwidth_hz;
} diag_config_apply_response_t;

typedef struct diag_config_snapshot {
    uint8_t log_level;
    uint8_t notch_enabled;
    uint8_t reserved[2];
    uint32_t flags;
    char firmware_set[64];
    char firmware_dir[256];
    char own_firmware_dir[256];
    char notch_config_path[256];
    double notch_bandwidth_hz;
    uint32_t notch_offsets;
    uint32_t notch_rf;
    uint64_t notch_epoch;
} diag_config_snapshot_t;

typedef struct diag_policy_info {
    uint8_t policy_level;
    uint8_t reserved[3];
    uint32_t unlock_ttl_ms;
    uint32_t lease_ttl_ms;
    uint32_t flags;
    uint64_t capabilities;
} diag_policy_info_t;

typedef struct diag_audit_record {
    uint64_t seq;
    uint64_t ts_wall_ms;
    uint32_t client_pid;
    uint16_t opcode;
    uint16_t status;
    uint16_t slot_id;
    uint8_t level;
    uint8_t reserved;
    char detail[128];
} diag_audit_record_t;

typedef struct diag_audit_tail_request {
    uint64_t after_seq;
    uint16_t max_records;
    uint16_t reserved;
} diag_audit_tail_request_t;

typedef struct diag_audit_tail_response {
    uint64_t next_seq;
    uint16_t count;
    uint16_t reserved;
    diag_audit_record_t records[DIAG_IPC_MAX_AUDIT_RECORDS];
} diag_audit_tail_response_t;

typedef struct diag_lease_request {
    uint16_t slot_id;
    uint16_t reserved;
    uint32_t generation;
    uint32_t ttl_ms;
} diag_lease_request_t;

/* Experimental RSP1/RSP1A profile (L3, stream stopped). See core/device/Experimental.h. */
typedef struct diag_experimental_set_request {
    uint16_t slot_id;
    uint16_t reserved;
    uint32_t generation;
    uint32_t config;
} diag_experimental_set_request_t;

typedef struct diag_experimental_get_response {
    uint32_t config;
    uint32_t reserved;
} diag_experimental_get_response_t;

typedef struct diag_lease_response {
    uint32_t lease_id;
    uint32_t ttl_ms;
} diag_lease_response_t;

typedef struct diag_release_lease_request {
    uint32_t lease_id;
    uint32_t reserved;
} diag_release_lease_request_t;

typedef struct diag_slot_request {
    uint16_t slot_id;
    uint16_t reserved;
    uint32_t generation;
} diag_slot_request_t;

typedef struct diag_fwdiag_selftest_request {
    uint16_t slot_id;
    uint16_t reserved;
    uint32_t generation;
    uint8_t mask;
    uint8_t reserved2[3];
} diag_fwdiag_selftest_request_t;

typedef struct diag_fwdiag_selftest_response {
    uint8_t pass;
    uint8_t run;
    uint16_t reserved;
} diag_fwdiag_selftest_response_t;

typedef struct diag_fwdiag_unlock_response {
    uint32_t unlock_id;
    uint32_t ttl_ms;
} diag_fwdiag_unlock_response_t;

typedef struct diag_fwdiag_lock_request {
    uint32_t unlock_id;
    uint32_t reserved;
} diag_fwdiag_lock_request_t;

typedef struct diag_wreg_request {
    uint16_t slot_id;
    uint16_t reserved;
    uint32_t generation;
    uint8_t reg;
    uint8_t sync_flags;
    uint16_t reserved2;
    uint32_t value;
} diag_wreg_request_t;

typedef struct diag_wreg_response {
    uint32_t old_value;
    uint32_t reserved;
} diag_wreg_response_t;

typedef struct diag_rdreg_request {
    uint16_t slot_id;
    uint16_t reserved;
    uint32_t generation;
    uint8_t reg;
    uint8_t reserved2[3];
} diag_rdreg_request_t;

typedef struct diag_rdreg_response {
    uint32_t value;
    uint32_t reserved;
} diag_rdreg_response_t;

typedef struct diag_batch_wreg_request {
    uint16_t slot_id;
    uint16_t reserved;
    uint32_t generation;
    uint8_t count;
    uint8_t reserved2[3];
    uint32_t words[DIAG_IPC_MAX_BATCH];
} diag_batch_wreg_request_t;

typedef struct diag_batch_wreg_response {
    uint8_t applied;
    uint8_t error;
    uint16_t reserved;
} diag_batch_wreg_response_t;

typedef struct diag_spi_tuner_request {
    uint16_t slot_id;
    uint16_t reserved;
    uint32_t generation;
    uint32_t word;
    uint8_t sync_flags;
    uint8_t reserved2[3];
} diag_spi_tuner_request_t;

typedef struct diag_eeprom_read_request {
    uint16_t slot_id;
    uint16_t reserved;
    uint32_t generation;
    uint16_t addr;
    uint16_t len;
} diag_eeprom_read_request_t;

typedef struct diag_eeprom_read_response {
    uint16_t len;
    uint16_t reserved;
    uint8_t data[DIAG_IPC_MAX_EEPROM];
} diag_eeprom_read_response_t;

typedef struct diag_eeprom_write_request {
    uint16_t slot_id;
    uint16_t reserved;
    uint32_t generation;
    uint16_t addr;
    uint16_t len;
    uint8_t confirm;
    uint8_t reserved2[3];
    uint8_t data[DIAG_IPC_MAX_EEPROM];
} diag_eeprom_write_request_t;

/* SetLogFilePath (L1): путь файлового лога службы. Флаг DIAG_LOG_PATH_DEFAULT —
 * использовать путь по умолчанию вместо переданного path. Служба записывает
 * HKLM\SOFTWARE\SdrplayServiceApi\Log_File (Windows) и возвращает применённый путь.
 * Новый путь начинает использоваться файловым стоком при следующем старте службы;
 * сам файл создаётся сразу, чтобы GUI мог его прочитать. */
#define DIAG_LOG_PATH_DEFAULT 0x0001u
#define DIAG_LOG_PATH_MAX 512u

typedef struct diag_set_log_path_request {
    uint16_t flags; /* DIAG_LOG_PATH_DEFAULT */
    uint16_t reserved;
    uint32_t path_len; /* байт без завершающего NUL, ≤ DIAG_LOG_PATH_MAX-1 */
    char path[DIAG_LOG_PATH_MAX];
} diag_set_log_path_request_t;

typedef struct diag_set_log_path_response {
    uint16_t applied; /* 1 = реестр/файл настроены, 0 = ничего не менялось */
    uint16_t reserved;
    uint32_t path_len;
    char path[DIAG_LOG_PATH_MAX];
} diag_set_log_path_response_t;

typedef struct diag_reboot_request {
    uint16_t slot_id;
    uint16_t reserved;
    uint32_t generation;
    uint8_t confirm;
    uint8_t reserved2[3];
} diag_reboot_request_t;

#ifdef __cplusplus
} /* extern "C" */

/* Layout checks: the wire contract is fixed; sizes/offsets must stay unchanged. */
#include <cstddef>
static_assert(sizeof(diag_frame_header_t) == DIAG_IPC_HEADER_SIZE, "diag header size");
static_assert(offsetof(diag_frame_header_t, request_id) == 16, "diag header layout");
static_assert(offsetof(diag_frame_header_t, payload_len) == 24, "diag header layout");
static_assert(offsetof(diag_hello_request_t, proto_major) == 64, "hello layout");
static_assert(sizeof(diag_welcome_response_t) <= 96, "welcome layout");
static_assert(offsetof(diag_slot_info_t, serial) == 32, "slot info layout");
static_assert(offsetof(diag_slot_info_t, lease_id) == 12, "slot info lease layout");
static_assert(sizeof(diag_device_params_summary_t) == 56, "device params summary size");
static_assert(offsetof(diag_device_snapshot_t, dstats) > 0, "device snapshot layout");
static_assert(offsetof(diag_log_record_t, text) == 40, "log record layout");
static_assert(sizeof(diag_log_ring_response_t) <= DIAG_IPC_MAX_PAYLOAD, "log ring response fits payload");
static_assert(offsetof(diag_device_snapshot_t, overload) == 712, "v1.0 snapshot prefix");
static_assert(sizeof(diag_device_snapshot_t) == 792, "extended snapshot size");
static_assert(sizeof(diag_overload_stats_t) == 80, "overload stats size");
static_assert(offsetof(diag_overload_stats_t, flags) == 4, "overload stats layout");
static_assert(offsetof(diag_overload_stats_t, rms_dbfs_x10) == 8, "overload stats layout");
static_assert(offsetof(diag_overload_stats_t, transitions) == 28, "overload stats layout");
static_assert(offsetof(diag_overload_stats_t, clip_samples) == 32, "overload stats layout");
static_assert(offsetof(diag_overload_stats_t, last_change_ms) == 72, "overload stats layout");
static_assert(sizeof(diag_notch_config_t) == 32, "notch config header size");
static_assert(offsetof(diag_notch_config_t, bandwidth_hz) == 8, "notch config layout");
static_assert(offsetof(diag_notch_config_t, epoch) == 24, "notch config layout");
static_assert(sizeof(diag_config_apply_request_t) == 24, "apply config request size");
static_assert(offsetof(diag_config_apply_request_t, notch_bandwidth_hz) == 8, "apply config request layout");
static_assert(offsetof(diag_config_apply_request_t, offsets_count) == 16, "apply config request layout");
static_assert(sizeof(diag_config_apply_response_t) == 24, "apply config response size");
static_assert(offsetof(diag_config_apply_response_t, bandwidth_hz) == 16, "apply config response layout");
static_assert(sizeof(diag_config_snapshot_t) == 864, "config snapshot size");
static_assert(offsetof(diag_config_snapshot_t, notch_config_path) == 584, "config snapshot layout");
static_assert(offsetof(diag_config_snapshot_t, notch_bandwidth_hz) == 840, "config snapshot layout");
static_assert(offsetof(diag_config_snapshot_t, notch_epoch) == 856, "config snapshot layout");
static_assert(sizeof(diag_set_log_path_request_t) == 520, "set log path request size");
static_assert(sizeof(diag_set_log_path_response_t) == 520, "set log path response size");
#endif

#endif /* OPENRSP_DIAG_IPC_V2_H */
