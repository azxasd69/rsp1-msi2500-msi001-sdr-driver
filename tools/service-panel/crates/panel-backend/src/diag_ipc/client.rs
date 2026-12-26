//! Клиент Diag/Control v2: handshake, запросы с request_id и разбор ErrorDetail.

use std::collections::VecDeque;

use super::transport::PipeTransport;
use super::wire::{
    self, cstr, decode_frame, encode_frame, from_bytes, to_bytes, ApplyConfigRequest,
    ApplyConfigResponse, AuditRecord, AuditTailRequest, AuditTailResponse, BatchWregRequest,
    BatchWregResponse, ClearLogRequest, ConfigSnapshot, DeviceSnapshot, EepromReadRequest,
    EepromReadResponse, EepromWriteRequest, ErrorDetail, ExperimentalGetResponse,
    ExperimentalSetRequest, FwDiagLockRequest, FwDiagLog, FwDiagSelfTestRequest,
    FwDiagSelfTestResponse, FwDiagUnlockResponse, HelloRequest, LeaseRequest, LeaseResponse,
    LogRingRequest, LogRingResponse, NotchConfigHeader, PolicyInfo, RdregRequest, RdregResponse,
    RebootRequest, ReleaseLeaseRequest, ReloadNotchResponse, ServiceSnapshot, SetLogLevelRequest,
    SetLogLevelResponse, SetLogPathRequest, SetLogPathResponse, SlotInfo, SlotRequest,
    SpiTunerRequest, WelcomeResponse, WregRequest, WregResponse, HEADER_SIZE, SERVER_MAX_PAYLOAD,
    VERSION_MAJOR, VERSION_MINOR,
};
use super::DiagError;
use panel_domain::config::ConfigEdit;

pub type DiagResult<T> = Result<T, DiagError>;

pub struct DiagClient {
    transport: PipeTransport,
    next_id: u64,
    welcome: WelcomeResponse,
    max_payload: u32,
    pending_events: VecDeque<Vec<u8>>,
}

impl DiagClient {
    pub fn connect(connect_timeout_ms: u64, request_timeout_ms: u64) -> DiagResult<Self> {
        Self::connect_to(None, connect_timeout_ms, request_timeout_ms)
    }

    pub fn connect_to(
        pipe_name: Option<&str>,
        connect_timeout_ms: u64,
        request_timeout_ms: u64,
    ) -> DiagResult<Self> {
        let transport = match pipe_name {
            Some(name) => PipeTransport::connect_named(name, connect_timeout_ms)?,
            None => PipeTransport::connect(connect_timeout_ms)?,
        };
        let mut client = Self {
            transport,
            next_id: 1,
            welcome: unsafe { std::mem::zeroed() },
            max_payload: SERVER_MAX_PAYLOAD,
            pending_events: VecDeque::new(),
        };
        let mut hello: HelloRequest = unsafe { std::mem::zeroed() };
        write_cstr(&mut hello.client_name, env!("CARGO_PKG_NAME"));
        write_cstr(&mut hello.client_version, env!("CARGO_PKG_VERSION"));
        hello.proto_major = VERSION_MAJOR;
        hello.proto_minor = VERSION_MINOR;
        hello.desired_features = 1u64 << panel_domain::capabilities::service_cap::OVERLOAD_DIAG;
        let payload =
            match client.request(wire::opcode::HELLO, &to_bytes(&hello), request_timeout_ms) {
                Ok(p) => p,
                Err(DiagError::Service { status, detail })
                    if status == wire::status::UNSUPPORTED_VERSION =>
                {
                    let msg = detail
                        .as_deref()
                        .map(|d| cstr(&d.message))
                        .filter(|m| !m.is_empty())
                        .unwrap_or_else(|| "unsupported protocol version".to_string());
                    return Err(DiagError::UnsupportedVersion(msg));
                }
                Err(e) => return Err(e),
            };
        let welcome: WelcomeResponse = from_bytes(&payload).ok_or_else(|| {
            DiagError::Protocol(format!("Welcome: размер {} не 72", payload.len()))
        })?;
        if welcome.proto_major != VERSION_MAJOR {
            return Err(DiagError::UnsupportedVersion(format!(
                "v2 proto {}.{} (ожидается {}.x)",
                welcome.proto_major, welcome.proto_minor, VERSION_MAJOR
            )));
        }
        if welcome.max_payload == 0 {
            return Err(DiagError::Protocol("Welcome.max_payload == 0".into()));
        }
        client.max_payload = welcome.max_payload.min(SERVER_MAX_PAYLOAD);
        client.welcome = welcome;
        Ok(client)
    }

    pub fn welcome(&self) -> WelcomeResponse {
        self.welcome
    }

    pub fn service_snapshot(&mut self, timeout_ms: u64) -> DiagResult<ServiceSnapshot> {
        let payload = self.request(wire::opcode::GET_SERVICE_SNAPSHOT, &[], timeout_ms)?;
        from_bytes(&payload).ok_or_else(|| {
            DiagError::Protocol(format!("ServiceSnapshot: размер {} не 112", payload.len()))
        })
    }

    pub fn pending_event_count(&self) -> usize {
        self.pending_events.len()
    }

    fn pod<T: Copy>(&mut self, opcode: u16, payload: &[u8], timeout_ms: u64) -> DiagResult<T> {
        let body = self.request(opcode, payload, timeout_ms)?;
        from_bytes(&body).ok_or_else(|| {
            DiagError::Protocol(format!(
                "opcode 0x{opcode:04x}: размер {} не {}",
                body.len(),
                std::mem::size_of::<T>()
            ))
        })
    }

    pub fn config_snapshot(&mut self, timeout_ms: u64) -> DiagResult<ConfigSnapshot> {
        self.pod(wire::opcode::GET_CONFIG_SNAPSHOT, &[], timeout_ms)
    }

    pub fn policy_info(&mut self, timeout_ms: u64) -> DiagResult<PolicyInfo> {
        self.pod(wire::opcode::GET_POLICY_INFO, &[], timeout_ms)
    }

    pub fn slots(&mut self, timeout_ms: u64) -> DiagResult<Vec<SlotInfo>> {
        let body = self.request(wire::opcode::GET_SLOTS, &[], timeout_ms)?;
        let size = std::mem::size_of::<SlotInfo>();
        if body.len() % size != 0 {
            return Err(DiagError::Protocol(format!(
                "GetSlots: размер {} не кратен {size}",
                body.len()
            )));
        }
        let mut out = Vec::with_capacity(body.len() / size);
        for chunk in body.chunks_exact(size) {
            let mut slot: SlotInfo = unsafe { std::mem::zeroed() };
            unsafe {
                std::ptr::copy_nonoverlapping(
                    chunk.as_ptr(),
                    &mut slot as *mut SlotInfo as *mut u8,
                    size,
                );
            }
            out.push(slot);
        }
        Ok(out)
    }

    pub fn device_snapshot(
        &mut self,
        slot_id: u16,
        generation: u32,
        timeout_ms: u64,
    ) -> DiagResult<DeviceSnapshot> {
        let req = SlotRequest {
            slot_id,
            reserved: 0,
            generation,
        };
        let bytes = self.request(
            wire::opcode::GET_DEVICE_SNAPSHOT,
            &to_bytes(&req),
            timeout_ms,
        )?;
        wire::decode_device_snapshot(&bytes).ok_or_else(|| {
            DiagError::Protocol(format!(
                "DeviceSnapshot: unexpected payload size {}",
                bytes.len()
            ))
        })
    }

    pub fn log_ring(
        &mut self,
        req: &LogRingRequest,
        timeout_ms: u64,
    ) -> DiagResult<LogRingResponse> {
        self.pod(wire::opcode::GET_LOG_RING, &to_bytes(req), timeout_ms)
    }

    pub fn get_experimental(
        &mut self,
        slot_id: u16,
        generation: u32,
        timeout_ms: u64,
    ) -> DiagResult<u32> {
        let req = SlotRequest {
            slot_id,
            reserved: 0,
            generation,
        };
        let resp: ExperimentalGetResponse =
            self.pod(wire::opcode::GET_EXPERIMENTAL, &to_bytes(&req), timeout_ms)?;
        Ok(resp.config)
    }

    pub fn set_experimental(
        &mut self,
        slot_id: u16,
        generation: u32,
        config: u32,
        timeout_ms: u64,
    ) -> DiagResult<()> {
        let req = ExperimentalSetRequest {
            slot_id,
            reserved: 0,
            generation,
            config,
        };
        self.request(wire::opcode::SET_EXPERIMENTAL, &to_bytes(&req), timeout_ms)?;
        Ok(())
    }

    pub fn audit_tail(
        &mut self,
        after_seq: u64,
        max_records: u16,
        timeout_ms: u64,
    ) -> DiagResult<(Vec<AuditRecord>, u64)> {
        let req = AuditTailRequest {
            after_seq,
            max_records,
            reserved: 0,
        };
        let resp: AuditTailResponse =
            self.pod(wire::opcode::GET_AUDIT_TAIL, &to_bytes(&req), timeout_ms)?;
        let n = (resp.count as usize).min(wire::MAX_AUDIT_RECORDS);
        Ok((resp.records[..n].to_vec(), resp.next_seq))
    }

    pub fn set_log_level(
        &mut self,
        req: &SetLogLevelRequest,
        timeout_ms: u64,
    ) -> DiagResult<SetLogLevelResponse> {
        self.pod(wire::opcode::SET_LOG_LEVEL, &to_bytes(req), timeout_ms)
    }

    pub fn set_log_file_path(
        &mut self,
        path: Option<&str>,
        timeout_ms: u64,
    ) -> DiagResult<SetLogPathResponse> {
        let mut req = SetLogPathRequest {
            flags: 0,
            ..Default::default()
        };
        match path {
            Some(p) if !p.is_empty() => {
                let bytes = p.as_bytes();
                if bytes.len() > wire::LOG_PATH_MAX - 1 {
                    return Err(DiagError::Protocol(format!(
                        "SetLogFilePath: путь длиннее {}",
                        wire::LOG_PATH_MAX - 1
                    )));
                }
                req.path[..bytes.len()].copy_from_slice(bytes);
                req.path_len = bytes.len() as u32;
            }
            _ => {
                req.flags = wire::log_path_flag::DEFAULT;
                req.path_len = 0;
            }
        }
        self.pod(wire::opcode::SET_LOG_FILE_PATH, &to_bytes(&req), timeout_ms)
    }

    pub fn reload_notch(&mut self, timeout_ms: u64) -> DiagResult<ReloadNotchResponse> {
        self.pod(wire::opcode::RELOAD_NOTCH_CONFIG, &[], timeout_ms)
    }

    pub fn clear_log(&mut self, scope: u8, slot_id: u16, timeout_ms: u64) -> DiagResult<()> {
        let req = ClearLogRequest {
            scope,
            reserved: 0,
            slot_id,
        };
        self.request(wire::opcode::CLEAR_LOG_RING, &to_bytes(&req), timeout_ms)?;
        Ok(())
    }

    pub fn notch_config(
        &mut self,
        timeout_ms: u64,
    ) -> DiagResult<(NotchConfigHeader, Vec<f64>, Vec<f64>)> {
        let body = self.request(wire::opcode::GET_NOTCH_CONFIG, &[], timeout_ms)?;
        let hsize = std::mem::size_of::<NotchConfigHeader>();
        if body.len() < hsize {
            return Err(DiagError::Protocol(format!(
                "GetNotchConfig: короткий ответ {}",
                body.len()
            )));
        }
        let header: NotchConfigHeader = from_bytes(&body[..hsize])
            .ok_or_else(|| DiagError::Protocol("GetNotchConfig: заголовок".into()))?;
        let total = (header.offsets_count as usize)
            .checked_add(header.rf_count as usize)
            .ok_or_else(|| {
                DiagError::Protocol("GetNotchConfig: переполнение количества линий".into())
            })?;
        if total > wire::MAX_NOTCH_LINES || body.len() != hsize + total * 8 {
            return Err(DiagError::Protocol(format!(
                "GetNotchConfig: количество линий {total} не соответствует размеру {}",
                body.len()
            )));
        }
        let mut offsets = Vec::with_capacity(header.offsets_count as usize);
        let mut rf = Vec::with_capacity(header.rf_count as usize);
        let mut pos = hsize;
        for _ in 0..header.offsets_count {
            offsets.push(f64::from_le_bytes(body[pos..pos + 8].try_into().unwrap()));
            pos += 8;
        }
        for _ in 0..header.rf_count {
            rf.push(f64::from_le_bytes(body[pos..pos + 8].try_into().unwrap()));
            pos += 8;
        }
        Ok((header, offsets, rf))
    }

    pub fn apply_config(
        &mut self,
        edit: &ConfigEdit,
        timeout_ms: u64,
    ) -> DiagResult<ApplyConfigResponse> {
        let lines = edit.offsets_hz.len() + edit.rf_hz.len();
        if lines > wire::MAX_NOTCH_LINES {
            return Err(DiagError::Protocol(format!(
                "ApplyConfig: слишком много линий ({lines})"
            )));
        }
        let offsets_count = if edit.restore_defaults {
            0
        } else {
            edit.offsets_hz.len() as u16
        };
        let rf_count = if edit.restore_defaults {
            0
        } else {
            edit.rf_hz.len() as u16
        };
        let mut flags = 0u32;
        if edit.dry_run {
            flags |= wire::config_flag::DRY_RUN;
        }
        if edit.restore_defaults {
            flags |= wire::config_flag::RESTORE_DEFAULTS;
        }
        let req = ApplyConfigRequest {
            flags,
            log_level: edit.log_level.unwrap_or(wire::LOG_LEVEL_KEEP),
            notch_enabled: if edit.enabled { 1 } else { 0 },
            reserved: 0,
            notch_bandwidth_hz: edit.bandwidth_hz,
            offsets_count,
            rf_count,
        };
        let mut payload = to_bytes(&req);
        if !edit.restore_defaults {
            for v in &edit.offsets_hz {
                payload.extend_from_slice(&v.to_le_bytes());
            }
            for v in &edit.rf_hz {
                payload.extend_from_slice(&v.to_le_bytes());
            }
        }
        if payload.len() > self.max_payload as usize {
            return Err(DiagError::Protocol(format!(
                "ApplyConfig: payload {} Б превышает лимит {}",
                payload.len(),
                self.max_payload
            )));
        }
        self.pod(wire::opcode::APPLY_CONFIG, &payload, timeout_ms)
    }

    pub fn lease_acquire(
        &mut self,
        slot_id: u16,
        generation: u32,
        ttl_ms: u32,
        timeout_ms: u64,
    ) -> DiagResult<LeaseResponse> {
        let req = LeaseRequest {
            slot_id,
            reserved: 0,
            generation,
            ttl_ms,
        };
        self.pod(
            wire::opcode::ACQUIRE_EXCLUSIVE_LEASE,
            &to_bytes(&req),
            timeout_ms,
        )
    }

    pub fn lease_release(&mut self, lease_id: u32, timeout_ms: u64) -> DiagResult<()> {
        let req = ReleaseLeaseRequest {
            lease_id,
            reserved: 0,
        };
        self.request(
            wire::opcode::RELEASE_EXCLUSIVE_LEASE,
            &to_bytes(&req),
            timeout_ms,
        )?;
        Ok(())
    }

    pub fn fw_log_get(&mut self, req: &SlotRequest, timeout_ms: u64) -> DiagResult<FwDiagLog> {
        self.pod(wire::opcode::FWDIAG_LOG_GET, &to_bytes(req), timeout_ms)
    }

    pub fn fw_log_clear(&mut self, req: &SlotRequest, timeout_ms: u64) -> DiagResult<()> {
        self.request(wire::opcode::FWDIAG_LOG_CLEAR, &to_bytes(req), timeout_ms)?;
        Ok(())
    }

    pub fn fw_selftest(
        &mut self,
        req: &FwDiagSelfTestRequest,
        timeout_ms: u64,
    ) -> DiagResult<FwDiagSelfTestResponse> {
        self.pod(wire::opcode::FWDIAG_SELFTEST, &to_bytes(req), timeout_ms)
    }

    pub fn fw_unlock(
        &mut self,
        req: &SlotRequest,
        timeout_ms: u64,
    ) -> DiagResult<FwDiagUnlockResponse> {
        self.pod(wire::opcode::FWDIAG_UNLOCK, &to_bytes(req), timeout_ms)
    }

    pub fn fw_lock(&mut self, unlock_id: u32, timeout_ms: u64) -> DiagResult<()> {
        let req = FwDiagLockRequest {
            unlock_id,
            reserved: 0,
        };
        self.request(wire::opcode::FWDIAG_LOCK, &to_bytes(&req), timeout_ms)?;
        Ok(())
    }

    pub fn wreg(&mut self, req: &WregRequest, timeout_ms: u64) -> DiagResult<WregResponse> {
        self.pod(wire::opcode::WREG, &to_bytes(req), timeout_ms)
    }

    pub fn rdreg(&mut self, req: &RdregRequest, timeout_ms: u64) -> DiagResult<RdregResponse> {
        self.pod(wire::opcode::RDREG, &to_bytes(req), timeout_ms)
    }

    pub fn batch_wreg(
        &mut self,
        req: &BatchWregRequest,
        timeout_ms: u64,
    ) -> DiagResult<BatchWregResponse> {
        self.pod(wire::opcode::BATCH_WREG, &to_bytes(req), timeout_ms)
    }

    pub fn spi_tuner(&mut self, req: &SpiTunerRequest, timeout_ms: u64) -> DiagResult<()> {
        self.request(wire::opcode::SPI_TUNER, &to_bytes(req), timeout_ms)?;
        Ok(())
    }

    pub fn eeprom_read(&mut self, req: &EepromReadRequest, timeout_ms: u64) -> DiagResult<Vec<u8>> {
        let resp: EepromReadResponse =
            self.pod(wire::opcode::EEPROM_READ, &to_bytes(req), timeout_ms)?;
        let n = (resp.len as usize).min(wire::MAX_EEPROM);
        Ok(resp.data[..n].to_vec())
    }

    pub fn eeprom_write(&mut self, req: &EepromWriteRequest, timeout_ms: u64) -> DiagResult<()> {
        self.request(wire::opcode::EEPROM_WRITE, &to_bytes(req), timeout_ms)?;
        Ok(())
    }

    pub fn reboot_to_loader(&mut self, req: &RebootRequest, timeout_ms: u64) -> DiagResult<()> {
        self.request(wire::opcode::REBOOT_TO_LOADER, &to_bytes(req), timeout_ms)?;
        Ok(())
    }

    pub fn subscribe(
        &mut self,
        topics_mask: u32,
        min_level: u8,
        timeout_ms: u64,
    ) -> DiagResult<()> {
        let req = wire::SubscribeRequest {
            topics_mask,
            slot_filter: wire::SLOT_NONE,
            min_level,
            reserved: 0,
            max_rate_hz: 0,
            reserved2: 0,
        };
        self.request(wire::opcode::SUBSCRIBE, &to_bytes(&req), timeout_ms)?;
        Ok(())
    }

    /// Читает накопившиеся события v2 (включая полученные во время обычных запросов).
    pub fn poll_events(&mut self, timeout_ms: u64) -> DiagResult<Vec<wire::EventRecord>> {
        let mut out = Vec::new();
        let size = std::mem::size_of::<wire::EventRecord>();
        while let Some(body) = self.pending_events.pop_front() {
            if body.len() == size {
                if let Some(ev) = from_bytes::<wire::EventRecord>(&body) {
                    out.push(ev);
                }
            }
        }
        let mut waited = false;
        loop {
            let wait = if waited { 1 } else { timeout_ms };
            match self.transport.recv(wait.max(1), self.max_payload) {
                Ok(bytes) => {
                    waited = true;
                    let (hdr, body) = decode_frame(&bytes).map_err(DiagError::Protocol)?;
                    if hdr.msg_type == wire::msg_type::EVENT && body.len() == size {
                        if let Some(ev) = from_bytes::<wire::EventRecord>(body) {
                            out.push(ev);
                        }
                    }
                    if out.len() >= 64 {
                        break;
                    }
                }
                Err(DiagError::Timeout) => break,
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }

    fn request(&mut self, opcode: u16, payload: &[u8], timeout_ms: u64) -> DiagResult<Vec<u8>> {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let frame = encode_frame(wire::msg_type::REQUEST, opcode, id, payload)
            .map_err(DiagError::Protocol)?;
        self.transport.send(&frame)?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms);
        loop {
            let left = deadline
                .saturating_duration_since(std::time::Instant::now())
                .as_millis();
            if left == 0 && std::time::Instant::now() >= deadline {
                return Err(DiagError::Timeout);
            }
            let bytes = self
                .transport
                .recv(left.min(u64::MAX as u128) as u64, self.max_payload)?;
            let (hdr, body) = decode_frame(&bytes).map_err(DiagError::Protocol)?;
            if hdr.proto_major != VERSION_MAJOR {
                return Err(DiagError::UnsupportedVersion(format!(
                    "ответ v2 proto {}.{}",
                    hdr.proto_major, hdr.proto_minor
                )));
            }
            if hdr.msg_type == wire::msg_type::EVENT {
                self.pending_events.push_back(body.to_vec());
                if self.pending_events.len() > 64 {
                    self.pending_events.pop_front();
                }
                continue;
            }
            if hdr.msg_type != wire::msg_type::RESPONSE {
                return Err(DiagError::Protocol(format!(
                    "неожиданный msg_type {}",
                    hdr.msg_type
                )));
            }
            if hdr.request_id != id {
                // Устаревший ответ другого запроса игнорируем до дедлайна.
                continue;
            }
            if hdr.status != wire::status::OK {
                let detail = if body.len() == std::mem::size_of::<ErrorDetail>() {
                    from_bytes::<ErrorDetail>(body).map(Box::new)
                } else {
                    None
                };
                return Err(DiagError::Service {
                    status: hdr.status,
                    detail,
                });
            }
            return Ok(body.to_vec());
        }
    }
}

fn write_cstr<const N: usize>(dst: &mut [u8; N], text: &str) {
    let bytes = text.as_bytes();
    let n = bytes.len().min(N.saturating_sub(1));
    dst[..n].copy_from_slice(&bytes[..n]);
    dst[n] = 0;
}

pub fn welcome_service_version(w: &WelcomeResponse) -> String {
    cstr(&w.service_version)
}

pub fn welcome_api_version(w: &WelcomeResponse) -> f32 {
    f32::from_bits(w.api_version_bits)
}

pub fn snapshot_build_tag(s: &ServiceSnapshot) -> String {
    cstr(&s.build_tag)
}

#[allow(dead_code)]
fn _keep_header_import() -> usize {
    HEADER_SIZE
}
