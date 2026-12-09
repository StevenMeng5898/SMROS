//! Minimal FxFS-shaped object store for SMROS userspace bring-up.
//!
//! This is not a direct import of Fuchsia FxFS. It preserves the shape that
//! SMROS needs first: stable object ids, explicit directory entries, object
//! attributes, file contents, private component storage roots, and a small
//! logical journal with an in-memory replay model. The object store now syncs
//! a compact image into the userspace QEMU virtual block driver when that
//! driver is available.

#![allow(dead_code)]
#![allow(static_mut_refs)]

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use crate::user_level::{drivers, host_share, user_logic};

const FXFS_ROOT_OBJECT_ID: u64 = 1;
const FXFS_MAX_OBJECTS: usize = 8192;
const FXFS_MAX_DIRENTS: usize = 8192;
const FXFS_MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
const FXFS_MAX_JOURNAL_RECORDS: usize = 1024;
const FXFS_SHARED_ROOT: &str = "/shared";
const FXFS_HOST_SHARE_DELETED_PATH: &str = "/config/host-share-deleted";
const FXFS_SHARED_VM_DEMO2_RELATIVE: &str = "vm-linux-demo2.xml";
const FXFS_SHARED_VM_DEMO2_PATH: &str = "/shared/vm-linux-demo2.xml";
const FXFS_BLOCK_MAGIC: u32 = 0x5346_5846;
const FXFS_BLOCK_VERSION: u16 = 1;
const FXFS_BLOCK_HEADER_LEN: u16 = 56;
const FXFS_BLOCK_SLOT_COUNT: usize = 2;
const FXFS_MIN_SLOT_BYTES: usize = 64 * 1024;
const FXFS_DEFAULT_UID: u32 = 0;
const FXFS_DEFAULT_GID: u32 = 0;
const FXFS_DIR_MODE: u32 = user_logic::FXFS_SYSTEM_DIRECTORY_MODE;
const FXFS_FILE_MODE: u32 = 0o100644;
const FXFS_ROOT_LINK_COUNT: u32 = 2;
const FXFS_FILE_LINK_COUNT: u32 = 1;
const FXFS_SERIALIZED_OBJECT_FIXED_BYTES: usize = 61;
const FXFS_SERIALIZED_DIRENT_FIXED_BYTES: usize = 18;
const FXFS_SERIALIZED_JOURNAL_FIXED_BYTES: usize = 33;
const FXFS_VM_DEMO_PATH: &str = "/config/vm-demo.xml";
const FXFS_VM_DEMO2_PATH: &str = "/config/vm-demo2.xml";
const FXFS_STALE_PLC_DEMO_NAME: &[u8] = b"<vm name=\"plc-demo\">";
const FXFS_STALE_LINUX_DEMO_NAME: &[u8] = b"<vm name=\"linux-demo\">";
const FXFS_VM_DEMO_XML: &[u8] = b"<vm name=\"plc-demo\"><cpu time_slice_us=\"1000\" priority=\"80\"></cpu><memory bytes=\"67108864\"></memory><restart policy=\"on-crash\" limit=\"3\"></restart><linux kernel=\"host_shared/linux/Image\" initrd=\"host_shared/linux/initrd.img\" append=\"console=ttyAMA0 root=/dev/ram0 rw rdinit=/init\"></linux><qemu machine=\"virt\" cpu=\"cortex-a57\" smp=\"1\" memory=\"512M\" display=\"gtk\" serial=\"vc\"></qemu><launcher port=\"7070\"></launcher></vm>";
const FXFS_VM_DEMO2_XML: &[u8] = b"<vm name=\"plc-demo2\"><cpu time_slice_us=\"1000\" priority=\"80\"></cpu><memory bytes=\"67108864\"></memory><restart policy=\"on-crash\" limit=\"3\"></restart><linux kernel=\"host_shared/linux/Image\" initrd=\"host_shared/linux/initrd.img\" append=\"console=ttyAMA0 root=/dev/ram0 rw rdinit=/init\"></linux><qemu machine=\"virt\" cpu=\"cortex-a57\" smp=\"1\" memory=\"512M\" display=\"gtk\" serial=\"vc\"></qemu><launcher port=\"7070\"></launcher></vm>";

fn is_ephemeral_shm_path(path: &str) -> bool {
    path.starts_with("/dev/shm/")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxfsNodeKind {
    Directory,
    File,
}

impl FxfsNodeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            FxfsNodeKind::Directory => "dir",
            FxfsNodeKind::File => "file",
        }
    }

    fn default_mode(self) -> u32 {
        match self {
            FxfsNodeKind::Directory => FXFS_DIR_MODE,
            FxfsNodeKind::File => FXFS_FILE_MODE,
        }
    }

    fn default_link_count(self) -> u32 {
        match self {
            FxfsNodeKind::Directory => FXFS_ROOT_LINK_COUNT,
            FxfsNodeKind::File => FXFS_FILE_LINK_COUNT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxfsError {
    NotMounted,
    InvalidPath,
    NotFound,
    AlreadyExists,
    NoSpace,
    NotDirectory,
    IsDirectory,
    NotFile,
    InvalidOffset,
    StorageUnavailable,
    StorageCorrupt,
    PermissionDenied,
}

impl FxfsError {
    pub fn as_str(self) -> &'static str {
        match self {
            FxfsError::NotMounted => "not-mounted",
            FxfsError::InvalidPath => "invalid-path",
            FxfsError::NotFound => "not-found",
            FxfsError::AlreadyExists => "already-exists",
            FxfsError::NoSpace => "no-space",
            FxfsError::NotDirectory => "not-directory",
            FxfsError::IsDirectory => "is-directory",
            FxfsError::NotFile => "not-file",
            FxfsError::InvalidOffset => "invalid-offset",
            FxfsError::StorageUnavailable => "storage-unavailable",
            FxfsError::StorageCorrupt => "storage-corrupt",
            FxfsError::PermissionDenied => "permission-denied",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxfsJournalOp {
    Mount,
    CreateDir,
    CreateFile,
    DeleteFile,
    WriteFile,
    AppendFile,
    TruncateFile,
    ReadFile,
    Lookup,
    SetAttributes,
    Replay,
}

#[derive(Clone, Copy, Debug)]
pub struct FxfsJournalRecord {
    pub sequence: u64,
    pub op: FxfsJournalOp,
    pub object_id: u64,
    pub parent_id: u64,
    pub size: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FxfsAttributes {
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub size: usize,
    pub created_at: u64,
    pub modified_at: u64,
    pub accessed_at: u64,
    pub link_count: u32,
}

impl FxfsAttributes {
    fn new(kind: FxfsNodeKind, sequence: u64, size: usize) -> Self {
        Self {
            mode: kind.default_mode(),
            uid: FXFS_DEFAULT_UID,
            gid: FXFS_DEFAULT_GID,
            size,
            created_at: sequence,
            modified_at: sequence,
            accessed_at: sequence,
            link_count: kind.default_link_count(),
        }
    }
}

#[derive(Clone, Debug)]
struct FxfsObject {
    object_id: u64,
    kind: FxfsNodeKind,
    data: Vec<u8>,
    attrs: FxfsAttributes,
}

#[derive(Clone, Debug)]
struct FxfsDirectoryEntry {
    parent_id: u64,
    name: String,
    object_id: u64,
}

fn fxfs_relative_path_from_shared(
    object_id: u64,
    shared_id: u64,
    dirents: &[FxfsDirectoryEntry],
) -> Option<String> {
    if object_id == shared_id {
        return Some(String::new());
    }

    let mut parts: Vec<&str> = Vec::new();
    let mut current = object_id;
    for _ in 0..dirents.len() {
        let dirent = dirents.iter().find(|entry| entry.object_id == current)?;
        if dirent.parent_id == shared_id {
            parts.push(dirent.name.as_str());
            let mut relative = String::new();
            for part in parts.iter().rev() {
                if !relative.is_empty() {
                    relative.push('/');
                }
                relative.push_str(part);
            }
            return Some(relative);
        }
        if dirent.parent_id == FXFS_ROOT_OBJECT_ID {
            return None;
        }
        parts.push(dirent.name.as_str());
        current = dirent.parent_id;
    }
    None
}

fn fxfs_object_matches_snapshot(object: &FxfsObject, snapshot: &[u8]) -> bool {
    object.data.as_slice() == snapshot
        || (object.data.is_empty() && object.attrs.size == snapshot.len())
}

fn fxfs_object_is_snapshot_placeholder(object: &FxfsObject, snapshot: &[u8]) -> bool {
    object.data.is_empty() && object.attrs.size == snapshot.len()
}

struct LoadedFxfsImage {
    active_slot: usize,
    next_object_id: u64,
    sequence: u64,
    replayed_records: usize,
    objects: Vec<FxfsObject>,
    dirents: Vec<FxfsDirectoryEntry>,
    journal: Vec<FxfsJournalRecord>,
}

#[derive(Clone, Debug)]
pub struct FxfsDirEntry {
    pub object_id: u64,
    pub kind: FxfsNodeKind,
    pub attrs: FxfsAttributes,
    pub size: usize,
    pub name: String,
}

#[derive(Clone, Copy, Debug)]
pub struct FxfsStats {
    pub mounted: bool,
    pub block_backed: bool,
    pub last_sync_ok: bool,
    pub last_storage_error: Option<FxfsError>,
    pub block_bytes: usize,
    pub storage_slots: usize,
    pub active_slot: usize,
    pub slot_bytes: usize,
    pub nodes: usize,
    pub directories: usize,
    pub files: usize,
    pub dir_entries: usize,
    pub bytes: usize,
    pub journal_records: usize,
    pub replayed_records: usize,
    pub sequence: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct FxfsCursor {
    object_id: u64,
    offset: usize,
}

pub struct FxfsPersistGuard {
    active: bool,
}

impl FxfsCursor {
    pub fn object_id(self) -> u64 {
        self.object_id
    }

    pub fn offset(self) -> usize {
        self.offset
    }
}

fn push_u8(out: &mut Vec<u8>, value: u8) {
    out.push(value);
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn try_reserve_vec<T>(out: &mut Vec<T>, additional: usize) -> Result<(), FxfsError> {
    out.try_reserve_exact(additional)
        .map_err(|_| FxfsError::NoSpace)
}

fn copy_bytes(data: &[u8]) -> Result<Vec<u8>, FxfsError> {
    let mut out = Vec::new();
    try_reserve_vec(&mut out, data.len())?;
    out.extend_from_slice(data);
    Ok(out)
}

fn copy_string(data: &str) -> Result<String, FxfsError> {
    let mut out = String::new();
    out.try_reserve_exact(data.len())
        .map_err(|_| FxfsError::NoSpace)?;
    out.push_str(data);
    Ok(out)
}

fn checked_add_len(value: usize, additional: usize) -> Result<usize, FxfsError> {
    value.checked_add(additional).ok_or(FxfsError::NoSpace)
}

fn write_bytes_at(out: &mut [u8], pos: &mut usize, bytes: &[u8]) -> Result<(), FxfsError> {
    let end = pos.checked_add(bytes.len()).ok_or(FxfsError::NoSpace)?;
    if end > out.len() {
        return Err(FxfsError::NoSpace);
    }
    out[*pos..end].copy_from_slice(bytes);
    *pos = end;
    Ok(())
}

fn write_u16_at(out: &mut [u8], pos: &mut usize, value: u16) -> Result<(), FxfsError> {
    write_bytes_at(out, pos, &value.to_le_bytes())
}

fn write_u32_at(out: &mut [u8], pos: &mut usize, value: u32) -> Result<(), FxfsError> {
    write_bytes_at(out, pos, &value.to_le_bytes())
}

fn write_u64_at(out: &mut [u8], pos: &mut usize, value: u64) -> Result<(), FxfsError> {
    write_bytes_at(out, pos, &value.to_le_bytes())
}

fn read_bytes<'a>(data: &'a [u8], pos: &mut usize, len: usize) -> Result<&'a [u8], FxfsError> {
    let end = pos.checked_add(len).ok_or(FxfsError::StorageCorrupt)?;
    if end > data.len() {
        return Err(FxfsError::StorageCorrupt);
    }
    let bytes = &data[*pos..end];
    *pos = end;
    Ok(bytes)
}

fn read_u8(data: &[u8], pos: &mut usize) -> Result<u8, FxfsError> {
    Ok(read_bytes(data, pos, 1)?[0])
}

fn read_u16(data: &[u8], pos: &mut usize) -> Result<u16, FxfsError> {
    let bytes = read_bytes(data, pos, 2)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], pos: &mut usize) -> Result<u32, FxfsError> {
    let bytes = read_bytes(data, pos, 4)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_u64(data: &[u8], pos: &mut usize) -> Result<u64, FxfsError> {
    let bytes = read_bytes(data, pos, 8)?;
    Ok(u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ]))
}

const FXFS_PERSIST_BUFFER_LEN: usize = 64 * 1024;

fn fxfs_checksum_add(checksum: &mut u32, data: &[u8]) {
    for byte in data {
        *checksum = checksum.rotate_left(5).wrapping_add(*byte as u32);
    }
}

fn fxfs_checksum(data: &[u8]) -> u32 {
    let mut checksum = 0u32;
    fxfs_checksum_add(&mut checksum, data);
    checksum
}

struct PersistPlan {
    object_ids: Vec<u64>,
    object_id_set: BTreeSet<u64>,
    shm_ids: BTreeSet<u64>,
    dirent_count: usize,
    image_len: usize,
}

trait FxfsImageSink {
    fn write_bytes(&mut self, data: &[u8]) -> Result<(), FxfsError>;
}

fn sink_write_u8<S: FxfsImageSink>(sink: &mut S, value: u8) -> Result<(), FxfsError> {
    sink.write_bytes(&[value])
}

fn sink_write_u16<S: FxfsImageSink>(sink: &mut S, value: u16) -> Result<(), FxfsError> {
    sink.write_bytes(&value.to_le_bytes())
}

fn sink_write_u32<S: FxfsImageSink>(sink: &mut S, value: u32) -> Result<(), FxfsError> {
    sink.write_bytes(&value.to_le_bytes())
}

fn sink_write_u64<S: FxfsImageSink>(sink: &mut S, value: u64) -> Result<(), FxfsError> {
    sink.write_bytes(&value.to_le_bytes())
}

struct SliceImageSink<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl FxfsImageSink for SliceImageSink<'_> {
    fn write_bytes(&mut self, data: &[u8]) -> Result<(), FxfsError> {
        write_bytes_at(self.buf, &mut self.pos, data)
    }
}

struct BlockImageSink {
    slot_offset: usize,
    pos: usize,
    filled: usize,
    checksum: u32,
    buf: [u8; FXFS_PERSIST_BUFFER_LEN],
}

impl BlockImageSink {
    fn new(slot_offset: usize) -> Self {
        Self {
            slot_offset,
            pos: 0,
            filled: 0,
            checksum: 0,
            buf: [0; FXFS_PERSIST_BUFFER_LEN],
        }
    }

    fn flush(&mut self) -> Result<(), FxfsError> {
        if self.filled == 0 {
            return Ok(());
        }
        let start = self
            .pos
            .checked_sub(self.filled)
            .ok_or(FxfsError::NoSpace)?;
        drivers::block_write_at(self.slot_offset + start, &self.buf[..self.filled])
            .map_err(|_| FxfsError::StorageUnavailable)?;
        self.filled = 0;
        Ok(())
    }
}

impl FxfsImageSink for BlockImageSink {
    fn write_bytes(&mut self, mut data: &[u8]) -> Result<(), FxfsError> {
        while !data.is_empty() {
            if self.filled == self.buf.len() {
                self.flush()?;
            }
            let space = self.buf.len() - self.filled;
            let n = core::cmp::min(space, data.len());
            let chunk = &data[..n];
            self.buf[self.filled..self.filled + n].copy_from_slice(chunk);
            for (index, byte) in chunk.iter().enumerate() {
                if self.pos.saturating_add(index) >= FXFS_BLOCK_HEADER_LEN as usize {
                    self.checksum = self.checksum.rotate_left(5).wrapping_add(*byte as u32);
                }
            }
            self.filled += n;
            self.pos = checked_add_len(self.pos, n)?;
            data = &data[n..];
        }
        Ok(())
    }
}

fn fxfs_header_is_blank(header: &[u8]) -> bool {
    header.iter().all(|byte| *byte == 0)
}

fn fxfs_align_down(value: usize, align: usize) -> usize {
    if align == 0 {
        value
    } else {
        value - (value % align)
    }
}

fn fxfs_storage_layout() -> Result<(usize, usize), FxfsError> {
    let block_capacity = drivers::block_capacity();
    if block_capacity < FXFS_BLOCK_HEADER_LEN as usize {
        return Err(FxfsError::StorageUnavailable);
    }

    let block_size = drivers::block_size();
    let usable_capacity = if block_capacity > block_size {
        block_capacity - block_size
    } else {
        block_capacity
    };

    if usable_capacity >= FXFS_MIN_SLOT_BYTES * FXFS_BLOCK_SLOT_COUNT {
        let slot_size = fxfs_align_down(usable_capacity / FXFS_BLOCK_SLOT_COUNT, block_size);
        if slot_size >= FXFS_BLOCK_HEADER_LEN as usize {
            return Ok((FXFS_BLOCK_SLOT_COUNT, slot_size));
        }
    }

    Ok((1, usable_capacity))
}

fn fxfs_slot_offset(slot: usize, slot_size: usize) -> usize {
    slot.saturating_mul(slot_size)
}

fn kind_to_u8(kind: FxfsNodeKind) -> u8 {
    match kind {
        FxfsNodeKind::Directory => 1,
        FxfsNodeKind::File => 2,
    }
}

fn kind_from_u8(value: u8) -> Result<FxfsNodeKind, FxfsError> {
    match value {
        1 => Ok(FxfsNodeKind::Directory),
        2 => Ok(FxfsNodeKind::File),
        _ => Err(FxfsError::StorageCorrupt),
    }
}

fn journal_op_to_u8(op: FxfsJournalOp) -> u8 {
    match op {
        FxfsJournalOp::Mount => 1,
        FxfsJournalOp::CreateDir => 2,
        FxfsJournalOp::CreateFile => 3,
        FxfsJournalOp::DeleteFile => 4,
        FxfsJournalOp::WriteFile => 5,
        FxfsJournalOp::AppendFile => 6,
        FxfsJournalOp::TruncateFile => 7,
        FxfsJournalOp::ReadFile => 8,
        FxfsJournalOp::Lookup => 9,
        FxfsJournalOp::SetAttributes => 10,
        FxfsJournalOp::Replay => 11,
    }
}

fn journal_op_from_u8(value: u8) -> Result<FxfsJournalOp, FxfsError> {
    match value {
        1 => Ok(FxfsJournalOp::Mount),
        2 => Ok(FxfsJournalOp::CreateDir),
        3 => Ok(FxfsJournalOp::CreateFile),
        4 => Ok(FxfsJournalOp::DeleteFile),
        5 => Ok(FxfsJournalOp::WriteFile),
        6 => Ok(FxfsJournalOp::AppendFile),
        7 => Ok(FxfsJournalOp::TruncateFile),
        8 => Ok(FxfsJournalOp::ReadFile),
        9 => Ok(FxfsJournalOp::Lookup),
        10 => Ok(FxfsJournalOp::SetAttributes),
        11 => Ok(FxfsJournalOp::Replay),
        _ => Err(FxfsError::StorageCorrupt),
    }
}

fn fxfs_parent_path(path: &str) -> Option<String> {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() || trimmed == "/" {
        return None;
    }
    let split = trimmed.rfind('/')?;
    if split == 0 {
        Some(String::from("/"))
    } else {
        Some(String::from(&trimmed[..split]))
    }
}

fn fxfs_host_share_path(relative: &str) -> Result<String, FxfsError> {
    if relative.is_empty() || relative.starts_with('/') || relative.contains("//") {
        return Err(FxfsError::InvalidPath);
    }

    let mut path = String::from(FXFS_SHARED_ROOT);
    for part in relative.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err(FxfsError::InvalidPath);
        }
        path.push('/');
        path.push_str(part);
    }
    Ok(path)
}

fn fxfs_path_is_shared(path: &str) -> bool {
    path == FXFS_SHARED_ROOT
        || path
            .strip_prefix(FXFS_SHARED_ROOT)
            .map(|suffix| suffix.starts_with('/'))
            .unwrap_or(false)
}

fn fxfs_host_share_file_exists(relative: &str) -> bool {
    fxfs_host_share_file_data(relative).is_some()
}

fn fxfs_host_share_file_data(relative: &str) -> Option<&'static [u8]> {
    host_share::HOST_SHARE_FILES
        .binary_search_by(|file| file.path.cmp(relative))
        .ok()
        .map(|index| host_share::HOST_SHARE_FILES[index].data)
}

fn fxfs_host_share_dir_exists(relative: &str) -> bool {
    host_share::HOST_SHARE_DIRS
        .binary_search_by(|dir| dir.cmp(&relative))
        .is_ok()
}

fn fxfs_deleted_data_contains(data: &[u8], relative: &str) -> bool {
    let Ok(text) = core::str::from_utf8(data) else {
        return false;
    };
    text.lines().any(|line| line == relative)
}

fn fxfs_bytes_contains(data: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && data.windows(needle.len()).any(|window| window == needle)
}

fn fxfs_shared_relative_path(path: &str) -> Option<&str> {
    path.strip_prefix(FXFS_SHARED_ROOT)
        .and_then(|suffix| suffix.strip_prefix('/'))
        .filter(|relative| !relative.is_empty())
}

fn fxfs_copy_from_data(data: &[u8], offset: usize, out: &mut [u8]) -> Result<usize, FxfsError> {
    if offset >= data.len() {
        return Ok(0);
    }
    let available = data.len() - offset;
    let len = core::cmp::min(out.len(), available);
    out[..len].copy_from_slice(&data[offset..offset + len]);
    Ok(len)
}

pub struct FxfsState {
    mounted: bool,
    host_share_installed: bool,
    block_backed: bool,
    last_sync_ok: bool,
    last_storage_error: Option<FxfsError>,
    persist_suspended: usize,
    persist_pending: bool,
    active_slot: usize,
    next_object_id: u64,
    sequence: u64,
    replayed_records: usize,
    objects: Vec<FxfsObject>,
    dirents: Vec<FxfsDirectoryEntry>,
    journal: Vec<FxfsJournalRecord>,
}

impl FxfsState {
    fn new() -> Self {
        Self {
            mounted: false,
            host_share_installed: false,
            block_backed: false,
            last_sync_ok: false,
            last_storage_error: None,
            persist_suspended: 0,
            persist_pending: false,
            active_slot: 0,
            next_object_id: FXFS_ROOT_OBJECT_ID + 1,
            sequence: 0,
            replayed_records: 0,
            objects: Vec::new(),
            dirents: Vec::new(),
            journal: Vec::new(),
        }
    }

    fn ensure_mounted(&self) -> Result<(), FxfsError> {
        if self.mounted {
            Ok(())
        } else {
            Err(FxfsError::NotMounted)
        }
    }

    fn next_sequence(&mut self) -> u64 {
        self.sequence = self.sequence.saturating_add(1);
        self.sequence
    }

    fn record(&mut self, op: FxfsJournalOp, object_id: u64, parent_id: u64, size: usize) {
        let sequence = self.next_sequence();
        if self.journal.len() >= FXFS_MAX_JOURNAL_RECORDS {
            let _ = self.journal.remove(0);
        } else if try_reserve_vec(&mut self.journal, 1).is_err() {
            return;
        }
        self.journal.push(FxfsJournalRecord {
            sequence,
            op,
            object_id,
            parent_id,
            size,
        });
    }

    fn persist(&mut self) {
        if self.persist_suspended > 0 {
            self.persist_pending = true;
            return;
        }
        let _ = self.force_persist();
    }

    fn force_persist(&mut self) -> Result<(), FxfsError> {
        let pending = self.persist_pending;
        if !self.block_backed {
            let err = FxfsError::StorageUnavailable;
            self.persist_pending = pending;
            self.last_sync_ok = false;
            self.last_storage_error = Some(err);
            return Err(err);
        }
        match self.sync_to_block() {
            Ok(()) => {
                self.persist_pending = false;
                self.last_sync_ok = true;
                self.last_storage_error = None;
                Ok(())
            }
            Err(err) => {
                self.persist_pending = pending;
                self.last_sync_ok = false;
                self.last_storage_error = Some(err);
                Err(err)
            }
        }
    }

    fn suspend_persist(&mut self) {
        self.persist_suspended = self.persist_suspended.saturating_add(1);
    }

    fn resume_persist(&mut self) {
        if self.persist_suspended > 0 {
            self.persist_suspended -= 1;
        }
        if self.persist_suspended == 0 && self.persist_pending {
            self.persist();
        }
    }

    fn forget_pending_persist(&mut self) {
        self.persist_pending = false;
    }

    fn make_object(
        &mut self,
        object_id: u64,
        kind: FxfsNodeKind,
        data: &[u8],
    ) -> Result<FxfsObject, FxfsError> {
        let data = copy_bytes(data)?;
        let sequence = self.next_sequence();
        Ok(FxfsObject {
            object_id,
            kind,
            attrs: FxfsAttributes::new(kind, sequence, data.len()),
            data,
        })
    }

    fn root_object(&mut self) -> Result<FxfsObject, FxfsError> {
        self.make_object(FXFS_ROOT_OBJECT_ID, FxfsNodeKind::Directory, &[])
    }

    fn mount(&mut self) -> Result<(), FxfsError> {
        if self.mounted {
            return Ok(());
        }

        self.block_backed = drivers::init() && drivers::block_ready();
        self.last_sync_ok = false;
        self.last_storage_error = None;
        self.persist_suspended = 0;
        self.persist_pending = false;
        if self.block_backed {
            match self.load_from_block() {
                Ok(()) => {
                    self.last_sync_ok = true;
                    self.last_storage_error = None;
                    self.suspend_persist();
                    let result = (|| {
                        self.ensure_dir_tree("/dev/shm")?;
                        self.restore_locked_directory_modes()?;
                        self.ensure_dir_tree(FXFS_SHARED_ROOT)?;
                        let purged_ephemeral_shm = self.purge_ephemeral_shm()?;
                        self.install_default_configs()?;
                        self.install_host_share(false)?;
                        self.migrate_default_vm_configs()?;
                        if purged_ephemeral_shm {
                            self.persist();
                        }
                        Ok(())
                    })();
                    self.resume_persist();
                    result?;
                    return Ok(());
                }
                Err(FxfsError::NotFound) | Err(FxfsError::StorageCorrupt) => {}
                Err(err) => {
                    self.last_storage_error = Some(err);
                    return Err(err);
                }
            }
        }

        self.mounted = true;
        self.active_slot = 0;
        self.next_object_id = FXFS_ROOT_OBJECT_ID + 1;
        self.sequence = 0;
        self.replayed_records = 0;
        self.persist_suspended = 0;
        self.persist_pending = false;
        self.objects.clear();
        self.dirents.clear();
        self.journal.clear();
        let root = self.root_object()?;
        self.objects.push(root);
        self.record(
            FxfsJournalOp::Mount,
            FXFS_ROOT_OBJECT_ID,
            FXFS_ROOT_OBJECT_ID,
            0,
        );

        self.suspend_persist();
        let result = (|| {
            self.create_dir("/pkg")?;
            self.create_dir("/pkg/bin")?;
            self.create_dir("/data")?;
            self.create_dir("/dev")?;
            self.create_dir("/dev/shm")?;
            self.create_dir("/tmp")?;
            self.create_dir("/svc")?;
            self.create_dir("/config")?;
            self.create_dir("/config/build-info")?;
            self.create_dir(FXFS_SHARED_ROOT)?;
            self.write_file("/pkg/bin/component_manager", b"smros component manager")?;
            self.write_file("/pkg/bin/fxfs", b"smros fxfs service")?;
            self.write_file("/pkg/bin/user-init", b"smros user init")?;
            self.write_file("/config/build-info/product", b"SMROS-Fuchsia-minimal")?;
            self.install_default_configs()?;
            self.install_host_share_without_persist()?;
            self.migrate_default_vm_configs()?;
            self.host_share_installed = true;
            Ok(())
        })();
        self.resume_persist();
        result
    }

    fn collect_persist_plan(&self) -> Result<PersistPlan, FxfsError> {
        let mut persist_object_ids = Vec::new();
        let mut persist_object_id_set = BTreeSet::new();
        try_reserve_vec(&mut persist_object_ids, self.objects.len())?;
        if let Some(root_index) = self.find_object_index(FXFS_ROOT_OBJECT_ID) {
            persist_object_ids.push(self.objects[root_index].object_id);
            persist_object_id_set.insert(self.objects[root_index].object_id);
        }
        let shm_ids = self.ephemeral_shm_descendant_ids();
        let shared_ids = self.shared_object_ids();
        let mut index = 0usize;
        while index < persist_object_ids.len() {
            let parent_id = persist_object_ids[index];
            if shared_ids.contains(&parent_id) {
                index += 1;
                continue;
            }
            for dirent in self.dirents_for_parent(parent_id) {
                if shm_ids.contains(&dirent.object_id) {
                    continue;
                }
                if persist_object_id_set.insert(dirent.object_id) {
                    persist_object_ids.push(dirent.object_id);
                }
            }
            index += 1;
        }
        if let Some(shared_id) = self.child_object_id(FXFS_ROOT_OBJECT_ID, "shared") {
            let mut visiting = BTreeSet::new();
            self.collect_shared_persist_ids(
                shared_id,
                "",
                &mut persist_object_ids,
                &mut persist_object_id_set,
                &mut visiting,
            )?;
        }

        let persist_dirent_count = self
            .dirents
            .iter()
            .filter(|dirent| {
                persist_object_id_set.contains(&dirent.parent_id)
                    && persist_object_id_set.contains(&dirent.object_id)
                    && !shm_ids.contains(&dirent.object_id)
            })
            .count();

        let mut image_len = FXFS_BLOCK_HEADER_LEN as usize;
        for object_id in &persist_object_ids {
            let index = self
                .find_object_index(*object_id)
                .ok_or(FxfsError::NotFound)?;
            let object = &self.objects[index];
            image_len = checked_add_len(image_len, FXFS_SERIALIZED_OBJECT_FIXED_BYTES)?;
            image_len = checked_add_len(image_len, object.data.len())?;
        }
        for dirent in &self.dirents {
            if !persist_object_id_set.contains(&dirent.parent_id)
                || !persist_object_id_set.contains(&dirent.object_id)
                || shm_ids.contains(&dirent.object_id)
            {
                continue;
            }
            if dirent.name.len() > u16::MAX as usize {
                return Err(FxfsError::NoSpace);
            }
            image_len = checked_add_len(image_len, FXFS_SERIALIZED_DIRENT_FIXED_BYTES)?;
            image_len = checked_add_len(image_len, dirent.name.len())?;
        }
        image_len = checked_add_len(
            image_len,
            self.journal
                .len()
                .saturating_mul(FXFS_SERIALIZED_JOURNAL_FIXED_BYTES),
        )?;
        if image_len > drivers::block_capacity() || image_len > u32::MAX as usize {
            return Err(FxfsError::NoSpace);
        }

        Ok(PersistPlan {
            object_ids: persist_object_ids,
            object_id_set: persist_object_id_set,
            shm_ids,
            dirent_count: persist_dirent_count,
            image_len,
        })
    }

    fn collect_shared_persist_ids(
        &self,
        object_id: u64,
        relative: &str,
        persist_object_ids: &mut Vec<u64>,
        persist_object_id_set: &mut BTreeSet<u64>,
        visiting: &mut BTreeSet<u64>,
    ) -> Result<bool, FxfsError> {
        if !visiting.insert(object_id) {
            return Ok(true);
        }
        let index = self
            .find_object_index(object_id)
            .ok_or(FxfsError::NotFound)?;
        let object = &self.objects[index];
        let should_persist = match object.kind {
            FxfsNodeKind::File => match fxfs_host_share_file_data(relative) {
                Some(snapshot) => !fxfs_object_matches_snapshot(object, snapshot),
                None => true,
            },
            FxfsNodeKind::Directory => {
                let mut has_persisted_child = false;
                for dirent in self.dirents_for_parent(object_id) {
                    let mut child_relative = String::new();
                    let extra = if relative.is_empty() {
                        0
                    } else {
                        relative.len() + 1
                    };
                    child_relative
                        .try_reserve_exact(extra + dirent.name.len())
                        .map_err(|_| FxfsError::NoSpace)?;
                    if !relative.is_empty() {
                        child_relative.push_str(relative);
                        child_relative.push('/');
                    }
                    child_relative.push_str(dirent.name.as_str());
                    if self.collect_shared_persist_ids(
                        dirent.object_id,
                        child_relative.as_str(),
                        persist_object_ids,
                        persist_object_id_set,
                        visiting,
                    )? {
                        has_persisted_child = true;
                    }
                }
                relative.is_empty() || !fxfs_host_share_dir_exists(relative) || has_persisted_child
            }
        };
        if should_persist && persist_object_id_set.insert(object_id) {
            try_reserve_vec(persist_object_ids, 1)?;
            persist_object_ids.push(object_id);
        }
        Ok(should_persist)
    }

    fn write_image_header_bytes(
        &self,
        header: &mut [u8],
        plan: &PersistPlan,
        checksum: u32,
    ) -> Result<(), FxfsError> {
        let mut header_pos = 0usize;
        write_u32_at(header, &mut header_pos, FXFS_BLOCK_MAGIC)?;
        write_u16_at(header, &mut header_pos, FXFS_BLOCK_VERSION)?;
        write_u16_at(header, &mut header_pos, FXFS_BLOCK_HEADER_LEN)?;
        write_u32_at(header, &mut header_pos, plan.image_len as u32)?;
        write_u32_at(header, &mut header_pos, checksum)?;
        write_u64_at(header, &mut header_pos, self.next_object_id)?;
        write_u64_at(header, &mut header_pos, self.sequence)?;
        write_u64_at(header, &mut header_pos, self.replayed_records as u64)?;
        write_u32_at(header, &mut header_pos, plan.object_ids.len() as u32)?;
        write_u32_at(header, &mut header_pos, plan.dirent_count as u32)?;
        write_u32_at(header, &mut header_pos, self.journal.len() as u32)?;
        write_u32_at(header, &mut header_pos, 0)?;
        Ok(())
    }

    fn write_image_body<S: FxfsImageSink>(
        &self,
        plan: &PersistPlan,
        sink: &mut S,
    ) -> Result<(), FxfsError> {
        for object_id in &plan.object_ids {
            let index = self
                .find_object_index(*object_id)
                .ok_or(FxfsError::NotFound)?;
            let object = &self.objects[index];
            sink_write_u64(sink, object.object_id)?;
            sink_write_u8(sink, kind_to_u8(object.kind))?;
            sink_write_u32(sink, object.attrs.mode)?;
            sink_write_u32(sink, object.attrs.uid)?;
            sink_write_u32(sink, object.attrs.gid)?;
            sink_write_u64(sink, object.attrs.size as u64)?;
            sink_write_u64(sink, object.attrs.created_at)?;
            sink_write_u64(sink, object.attrs.modified_at)?;
            sink_write_u64(sink, object.attrs.accessed_at)?;
            sink_write_u32(sink, object.attrs.link_count)?;
            sink_write_u32(sink, object.data.len() as u32)?;
            sink.write_bytes(&object.data)?;
        }
        for dirent in &self.dirents {
            if !plan.object_id_set.contains(&dirent.parent_id)
                || !plan.object_id_set.contains(&dirent.object_id)
                || plan.shm_ids.contains(&dirent.object_id)
            {
                continue;
            }
            if dirent.name.len() > u16::MAX as usize {
                return Err(FxfsError::NoSpace);
            }
            sink_write_u64(sink, dirent.parent_id)?;
            sink_write_u64(sink, dirent.object_id)?;
            sink_write_u16(sink, dirent.name.len() as u16)?;
            sink.write_bytes(dirent.name.as_bytes())?;
        }
        for record in &self.journal {
            sink_write_u64(sink, record.sequence)?;
            sink_write_u8(sink, journal_op_to_u8(record.op))?;
            sink_write_u64(sink, record.object_id)?;
            sink_write_u64(sink, record.parent_id)?;
            sink_write_u64(sink, record.size as u64)?;
        }
        Ok(())
    }

    fn serialize_image(&self) -> Result<Vec<u8>, FxfsError> {
        let plan = self.collect_persist_plan()?;
        let mut image = Vec::new();
        try_reserve_vec(&mut image, plan.image_len)?;
        image.resize(plan.image_len, 0);
        let header_len = FXFS_BLOCK_HEADER_LEN as usize;
        {
            let mut sink = SliceImageSink {
                buf: &mut image[header_len..],
                pos: 0,
            };
            self.write_image_body(&plan, &mut sink)?;
            if sink.pos != plan.image_len - header_len {
                return Err(FxfsError::NoSpace);
            }
        }
        let checksum = fxfs_checksum(&image[header_len..]);
        self.write_image_header_bytes(&mut image[..header_len], &plan, checksum)?;
        Ok(image)
    }

    fn sync_to_block(&mut self) -> Result<(), FxfsError> {
        if !drivers::block_ready() {
            return Err(FxfsError::StorageUnavailable);
        }
        let plan = self.collect_persist_plan()?;
        let (slot_count, slot_size) = fxfs_storage_layout()?;
        if plan.image_len > slot_size {
            return Err(FxfsError::NoSpace);
        }

        let next_slot = if slot_count > 1 {
            (self.active_slot + 1) % slot_count
        } else {
            0
        };
        let offset = fxfs_slot_offset(next_slot, slot_size);
        let mut sink = BlockImageSink::new(offset);
        sink.write_bytes(&[0u8; FXFS_BLOCK_HEADER_LEN as usize])?;
        self.write_image_body(&plan, &mut sink)?;
        if sink.pos != plan.image_len {
            return Err(FxfsError::NoSpace);
        }
        sink.flush()?;
        let mut header = [0u8; FXFS_BLOCK_HEADER_LEN as usize];
        self.write_image_header_bytes(&mut header, &plan, sink.checksum)?;
        drivers::block_write_at(offset, &header).map_err(|_| FxfsError::StorageUnavailable)?;
        drivers::block_flush().map_err(|_| FxfsError::StorageUnavailable)?;
        self.active_slot = next_slot;
        Ok(())
    }

    fn load_image_from_slot(
        &self,
        slot: usize,
        slot_size: usize,
    ) -> Result<Option<LoadedFxfsImage>, FxfsError> {
        let mut header = [0u8; FXFS_BLOCK_HEADER_LEN as usize];
        let slot_offset = fxfs_slot_offset(slot, slot_size);
        drivers::block_read_at(slot_offset, &mut header)
            .map_err(|_| FxfsError::StorageUnavailable)?;
        if fxfs_header_is_blank(&header) {
            return Ok(None);
        }

        let mut pos = 0usize;
        if read_u32(&header, &mut pos)? != FXFS_BLOCK_MAGIC {
            return Err(FxfsError::StorageCorrupt);
        }
        if read_u16(&header, &mut pos)? != FXFS_BLOCK_VERSION {
            return Err(FxfsError::StorageCorrupt);
        }
        let header_len = read_u16(&header, &mut pos)? as usize;
        if header_len != FXFS_BLOCK_HEADER_LEN as usize {
            return Err(FxfsError::StorageCorrupt);
        }
        let total_len = read_u32(&header, &mut pos)? as usize;
        if total_len < header_len || total_len > slot_size {
            return Err(FxfsError::StorageCorrupt);
        }
        let checksum = read_u32(&header, &mut pos)?;
        let next_object_id = read_u64(&header, &mut pos)?;
        let sequence = read_u64(&header, &mut pos)?;
        let replayed_records = read_u64(&header, &mut pos)? as usize;
        let object_count = read_u32(&header, &mut pos)? as usize;
        let dirent_count = read_u32(&header, &mut pos)? as usize;
        let journal_count = read_u32(&header, &mut pos)? as usize;
        let _reserved = read_u32(&header, &mut pos)?;

        if object_count == 0
            || object_count > FXFS_MAX_OBJECTS
            || dirent_count > FXFS_MAX_DIRENTS
            || journal_count > FXFS_MAX_JOURNAL_RECORDS
        {
            return Err(FxfsError::StorageCorrupt);
        }

        let body_len = total_len - header_len;
        let mut body = Vec::new();
        try_reserve_vec(&mut body, body_len)?;
        body.resize(body_len, 0);
        if body_len > 0 {
            drivers::block_read_at(slot_offset + header_len, &mut body)
                .map_err(|_| FxfsError::StorageUnavailable)?;
        }
        if fxfs_checksum(&body) != checksum {
            return Err(FxfsError::StorageCorrupt);
        }

        let mut body_pos = 0usize;
        let mut objects = Vec::new();
        try_reserve_vec(&mut objects, object_count)?;
        for _ in 0..object_count {
            let object_id = read_u64(&body, &mut body_pos)?;
            let kind = kind_from_u8(read_u8(&body, &mut body_pos)?)?;
            let mode = read_u32(&body, &mut body_pos)?;
            let uid = read_u32(&body, &mut body_pos)?;
            let gid = read_u32(&body, &mut body_pos)?;
            let size = read_u64(&body, &mut body_pos)? as usize;
            let created_at = read_u64(&body, &mut body_pos)?;
            let modified_at = read_u64(&body, &mut body_pos)?;
            let accessed_at = read_u64(&body, &mut body_pos)?;
            let link_count = read_u32(&body, &mut body_pos)?;
            let data_len = read_u32(&body, &mut body_pos)? as usize;
            if !user_logic::fxfs_file_size_valid(size)
                || !user_logic::fxfs_file_size_valid(data_len)
                || data_len > size
                || (data_len != size && data_len != 0)
            {
                return Err(FxfsError::StorageCorrupt);
            }
            let data = copy_bytes(read_bytes(&body, &mut body_pos, data_len)?)?;
            objects.push(FxfsObject {
                object_id,
                kind,
                data,
                attrs: FxfsAttributes {
                    mode,
                    uid,
                    gid,
                    size,
                    created_at,
                    modified_at,
                    accessed_at,
                    link_count,
                },
            });
        }

        let mut dirents = Vec::new();
        try_reserve_vec(&mut dirents, dirent_count)?;
        for _ in 0..dirent_count {
            let parent_id = read_u64(&body, &mut body_pos)?;
            let object_id = read_u64(&body, &mut body_pos)?;
            let name_len = read_u16(&body, &mut body_pos)? as usize;
            let name_bytes = read_bytes(&body, &mut body_pos, name_len)?;
            let name = copy_string(
                core::str::from_utf8(name_bytes).map_err(|_| FxfsError::StorageCorrupt)?,
            )?;
            dirents.push(FxfsDirectoryEntry {
                parent_id,
                name,
                object_id,
            });
        }

        let shared_id = dirents
            .iter()
            .find(|entry| entry.parent_id == FXFS_ROOT_OBJECT_ID && entry.name == "shared")
            .map(|entry| entry.object_id);
        for object in &objects {
            if object.attrs.size == object.data.len() {
                continue;
            }
            if object.kind != FxfsNodeKind::File || !object.data.is_empty() {
                return Err(FxfsError::StorageCorrupt);
            }
            let Some(shared_id) = shared_id else {
                return Err(FxfsError::StorageCorrupt);
            };
            let Some(relative) =
                fxfs_relative_path_from_shared(object.object_id, shared_id, &dirents)
            else {
                return Err(FxfsError::StorageCorrupt);
            };
            let Some(snapshot) = fxfs_host_share_file_data(relative.as_str()) else {
                return Err(FxfsError::StorageCorrupt);
            };
            if snapshot.len() != object.attrs.size {
                return Err(FxfsError::StorageCorrupt);
            }
        }

        let mut journal = Vec::new();
        try_reserve_vec(&mut journal, journal_count)?;
        for _ in 0..journal_count {
            let sequence = read_u64(&body, &mut body_pos)?;
            let op = journal_op_from_u8(read_u8(&body, &mut body_pos)?)?;
            let object_id = read_u64(&body, &mut body_pos)?;
            let parent_id = read_u64(&body, &mut body_pos)?;
            let size = read_u64(&body, &mut body_pos)? as usize;
            journal.push(FxfsJournalRecord {
                sequence,
                op,
                object_id,
                parent_id,
                size,
            });
        }
        if body_pos != body.len() {
            return Err(FxfsError::StorageCorrupt);
        }
        if objects
            .iter()
            .position(|object| object.object_id == FXFS_ROOT_OBJECT_ID)
            .is_none()
        {
            return Err(FxfsError::StorageCorrupt);
        }

        Ok(Some(LoadedFxfsImage {
            active_slot: slot,
            next_object_id,
            sequence,
            replayed_records,
            objects,
            dirents,
            journal,
        }))
    }

    fn load_from_block(&mut self) -> Result<(), FxfsError> {
        if !drivers::block_ready() {
            return Err(FxfsError::StorageUnavailable);
        }

        let (slot_count, slot_size) = fxfs_storage_layout()?;
        let mut best: Option<LoadedFxfsImage> = None;
        let mut saw_corrupt = false;

        for slot in 0..slot_count {
            match self.load_image_from_slot(slot, slot_size) {
                Ok(Some(image)) => {
                    if best
                        .as_ref()
                        .map(|candidate| image.sequence > candidate.sequence)
                        .unwrap_or(true)
                    {
                        best = Some(image);
                    }
                }
                Ok(None) => {}
                Err(FxfsError::StorageCorrupt) => {
                    saw_corrupt = true;
                }
                Err(err) => return Err(err),
            }
        }

        let Some(image) = best else {
            // Every slot is empty or unreadable. A campaign disk left by an
            // interrupted persist must still boot: format a new filesystem
            // instead of failing QML/LVGL with "fxfs init".
            let _ = saw_corrupt;
            return Err(FxfsError::NotFound);
        };

        self.mounted = true;
        self.block_backed = true;
        self.last_sync_ok = true;
        self.active_slot = image.active_slot;
        self.next_object_id = image.next_object_id;
        self.sequence = image.sequence;
        self.replayed_records = image.replayed_records;
        self.objects = image.objects;
        self.sort_objects();
        self.dirents = image.dirents;
        self.sort_dirents();
        self.journal = image.journal;
        Ok(())
    }

    fn sort_objects(&mut self) {
        self.objects.sort_unstable_by_key(|object| object.object_id);
    }

    fn find_object_index(&self, object_id: u64) -> Option<usize> {
        self.objects
            .binary_search_by_key(&object_id, |object| object.object_id)
            .ok()
    }

    fn sort_dirents(&mut self) {
        self.dirents.sort_unstable_by(|left, right| {
            left.parent_id
                .cmp(&right.parent_id)
                .then_with(|| left.name.as_bytes().cmp(right.name.as_bytes()))
                .then_with(|| left.object_id.cmp(&right.object_id))
        });
    }

    fn find_dirent_index(&self, parent_id: u64, name: &str) -> Option<usize> {
        self.dirents
            .binary_search_by(|entry| {
                entry
                    .parent_id
                    .cmp(&parent_id)
                    .then_with(|| entry.name.as_bytes().cmp(name.as_bytes()))
            })
            .ok()
    }

    fn object_relative_path(&self, object_id: u64) -> Option<String> {
        let shared_id = self.child_object_id(FXFS_ROOT_OBJECT_ID, "shared")?;
        fxfs_relative_path_from_shared(object_id, shared_id, &self.dirents)
    }

    fn host_share_snapshot_for_object(&self, object_id: u64) -> Option<&'static [u8]> {
        let relative = self.object_relative_path(object_id)?;
        if self.host_share_deleted_contains(relative.as_str()) {
            return None;
        }
        fxfs_host_share_file_data(relative.as_str())
    }

    fn child_object_id(&self, parent_id: u64, name: &str) -> Option<u64> {
        self.find_dirent_index(parent_id, name)
            .map(|index| self.dirents[index].object_id)
    }

    fn dirents_for_parent(&self, parent_id: u64) -> &[FxfsDirectoryEntry] {
        let start = self
            .dirents
            .partition_point(|entry| entry.parent_id < parent_id);
        let end =
            start + self.dirents[start..].partition_point(|entry| entry.parent_id == parent_id);
        &self.dirents[start..end]
    }

    fn descendant_object_ids(&self, root_id: u64, include_root: bool) -> BTreeSet<u64> {
        let mut ids = BTreeSet::new();
        if include_root {
            ids.insert(root_id);
        }
        let mut stack = Vec::new();
        stack.push(root_id);
        while let Some(parent_id) = stack.pop() {
            for dirent in self.dirents_for_parent(parent_id) {
                if ids.insert(dirent.object_id) {
                    stack.push(dirent.object_id);
                }
            }
        }
        ids
    }

    fn shared_object_ids(&self) -> BTreeSet<u64> {
        match self.child_object_id(FXFS_ROOT_OBJECT_ID, "shared") {
            Some(shared_id) => self.descendant_object_ids(shared_id, true),
            None => BTreeSet::new(),
        }
    }

    fn ephemeral_shm_descendant_ids(&self) -> BTreeSet<u64> {
        let Some(dev_id) = self.child_object_id(FXFS_ROOT_OBJECT_ID, "dev") else {
            return BTreeSet::new();
        };
        let Some(shm_id) = self.child_object_id(dev_id, "shm") else {
            return BTreeSet::new();
        };
        self.descendant_object_ids(shm_id, false)
    }

    fn resolve_object_id(&self, path: &str) -> Result<u64, FxfsError> {
        self.ensure_mounted()?;
        if path == "/" {
            return Ok(FXFS_ROOT_OBJECT_ID);
        }
        if !path.starts_with('/') || path.ends_with("//") {
            return Err(FxfsError::InvalidPath);
        }

        let mut current = FXFS_ROOT_OBJECT_ID;
        for part in path.split('/').filter(|part| !part.is_empty()) {
            let current_index = self.find_object_index(current).ok_or(FxfsError::NotFound)?;
            if self.objects[current_index].kind != FxfsNodeKind::Directory {
                return Err(FxfsError::NotDirectory);
            }
            current = self
                .child_object_id(current, part)
                .ok_or(FxfsError::NotFound)?;
        }
        if self.find_object_index(current).is_none() {
            return Err(FxfsError::NotFound);
        }
        Ok(current)
    }

    fn resolve_path(&self, path: &str) -> Result<usize, FxfsError> {
        let object_id = self.resolve_object_id(path)?;
        self.find_object_index(object_id).ok_or(FxfsError::NotFound)
    }

    fn object_is_under_shared(&self, object_id: u64) -> bool {
        self.shared_object_ids().contains(&object_id)
    }

    fn object_is_under_ephemeral_shm(&self, object_id: u64) -> bool {
        self.ephemeral_shm_descendant_ids().contains(&object_id)
    }

    fn purge_ephemeral_shm(&mut self) -> Result<bool, FxfsError> {
        let Some(dev_id) = self.child_object_id(FXFS_ROOT_OBJECT_ID, "dev") else {
            return Ok(false);
        };
        let Some(shm_id) = self.child_object_id(dev_id, "shm") else {
            return Ok(false);
        };
        let mut paths = Vec::new();
        for dirent in self.dirents_for_parent(shm_id) {
            let mut path = String::from("/dev/shm/");
            path.push_str(dirent.name.as_str());
            paths.push(path);
        }

        let mut removed = false;
        for path in paths {
            let object_id = self.unlink_file(path.as_str())?;
            self.release_unlinked_file(object_id)?;
            removed = true;
        }
        Ok(removed)
    }

    fn parent_and_name<'a>(&self, path: &'a str) -> Result<(u64, &'a str), FxfsError> {
        self.ensure_mounted()?;
        if !path.starts_with('/') {
            return Err(FxfsError::InvalidPath);
        }

        let trimmed = path.trim_end_matches('/');
        if trimmed.is_empty() || trimmed == "/" {
            return Err(FxfsError::InvalidPath);
        }

        let split = trimmed.rfind('/').ok_or(FxfsError::InvalidPath)?;
        let (parent_path, name_with_slash) = trimmed.split_at(split);
        let name = &name_with_slash[1..];
        if name.is_empty() || name == "." || name == ".." {
            return Err(FxfsError::InvalidPath);
        }

        let parent_path = if parent_path.is_empty() {
            "/"
        } else {
            parent_path
        };
        let parent_id = self.resolve_object_id(parent_path)?;
        let parent_index = self
            .find_object_index(parent_id)
            .ok_or(FxfsError::NotFound)?;
        if self.objects[parent_index].kind != FxfsNodeKind::Directory {
            return Err(FxfsError::NotDirectory);
        }
        Ok((parent_id, name))
    }

    fn create_object(
        &mut self,
        parent_id: u64,
        name: &str,
        kind: FxfsNodeKind,
        data: &[u8],
    ) -> Result<u64, FxfsError> {
        if !user_logic::fxfs_node_capacity_valid(self.objects.len()) {
            return Err(FxfsError::NoSpace);
        }
        if !user_logic::fxfs_dirent_capacity_valid(self.dirents.len()) {
            return Err(FxfsError::NoSpace);
        }
        if !user_logic::fxfs_file_size_valid(data.len()) {
            return Err(FxfsError::NoSpace);
        }
        if self.find_dirent_index(parent_id, name).is_some() {
            return Err(FxfsError::AlreadyExists);
        }

        let object_id = self.next_object_id;
        let object = self.make_object(object_id, kind, data)?;
        let dirent_name = copy_string(name)?;
        try_reserve_vec(&mut self.objects, 1)?;
        try_reserve_vec(&mut self.dirents, 1)?;
        self.next_object_id = self.next_object_id.saturating_add(1);
        self.objects.push(object);
        self.sort_objects();
        self.dirents.push(FxfsDirectoryEntry {
            parent_id,
            name: dirent_name,
            object_id,
        });
        self.sort_dirents();
        self.touch_directory(parent_id);
        Ok(object_id)
    }

    fn touch_directory(&mut self, object_id: u64) {
        let sequence = self.next_sequence();
        if let Some(index) = self.find_object_index(object_id) {
            let attrs = &mut self.objects[index].attrs;
            attrs.modified_at = sequence;
            attrs.accessed_at = sequence;
        }
    }

    fn touch_file_write(&mut self, index: usize) {
        let sequence = self.next_sequence();
        let object = &mut self.objects[index];
        object.attrs.size = object.data.len();
        object.attrs.modified_at = sequence;
        object.attrs.accessed_at = sequence;
    }

    fn touch_file_read(&mut self, index: usize) {
        let sequence = self.next_sequence();
        self.objects[index].attrs.accessed_at = sequence;
    }

    fn create_dir(&mut self, path: &str) -> Result<u64, FxfsError> {
        let (parent_id, name) = self.parent_and_name(path)?;
        if let Some(object_id) = self.child_object_id(parent_id, name) {
            let index = self
                .find_object_index(object_id)
                .ok_or(FxfsError::NotFound)?;
            if self.objects[index].kind == FxfsNodeKind::Directory {
                return Ok(object_id);
            }
            return Err(FxfsError::NotDirectory);
        }
        let object_id = self.create_object(parent_id, name, FxfsNodeKind::Directory, &[])?;
        self.record(FxfsJournalOp::CreateDir, object_id, parent_id, 0);
        self.persist();
        Ok(object_id)
    }

    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<usize, FxfsError> {
        self.ensure_mounted()?;
        if !user_logic::fxfs_file_size_valid(data.len()) {
            return Err(FxfsError::NoSpace);
        }

        match self.resolve_path(path) {
            Ok(index) => {
                if self.objects[index].kind == FxfsNodeKind::Directory {
                    return Err(FxfsError::IsDirectory);
                }
                if let Some(snapshot) =
                    self.host_share_snapshot_for_object(self.objects[index].object_id)
                {
                    if snapshot == data {
                        let sequence = self.next_sequence();
                        self.objects[index].data.clear();
                        self.objects[index].attrs.size = snapshot.len();
                        self.objects[index].attrs.modified_at = sequence;
                        self.objects[index].attrs.accessed_at = sequence;
                        return Ok(data.len());
                    }
                }
                let matches_existing_data = self.objects[index].data.as_slice() == data;
                let is_snapshot_placeholder = self
                    .host_share_snapshot_for_object(self.objects[index].object_id)
                    .map(|snapshot| {
                        fxfs_object_is_snapshot_placeholder(&self.objects[index], snapshot)
                    })
                    .unwrap_or(false);
                if matches_existing_data && !is_snapshot_placeholder {
                    return Ok(data.len());
                }
                let current_len = self.objects[index].data.len();
                if data.len() > current_len {
                    try_reserve_vec(&mut self.objects[index].data, data.len() - current_len)?;
                }
                self.objects[index].data.clear();
                self.objects[index].data.extend_from_slice(data);
                self.touch_file_write(index);
                let object_id = self.objects[index].object_id;
                self.record(FxfsJournalOp::WriteFile, object_id, 0, data.len());
                if !is_ephemeral_shm_path(path) {
                    self.persist();
                }
                Ok(data.len())
            }
            Err(FxfsError::NotFound) => {
                let (parent_id, name) = self.parent_and_name(path)?;
                let object_id = self.create_object(parent_id, name, FxfsNodeKind::File, data)?;
                self.record(FxfsJournalOp::CreateFile, object_id, parent_id, data.len());
                self.record(FxfsJournalOp::WriteFile, object_id, parent_id, data.len());
                if !is_ephemeral_shm_path(path) {
                    self.persist();
                }
                Ok(data.len())
            }
            Err(err) => Err(err),
        }
    }

    fn link_file(&mut self, old_path: &str, new_path: &str) -> Result<(), FxfsError> {
        let source_index = self.resolve_path(old_path)?;
        if self.objects[source_index].kind != FxfsNodeKind::File {
            return Err(FxfsError::NotFile);
        }
        let (parent_id, name) = self.parent_and_name(new_path)?;
        if self.find_dirent_index(parent_id, name).is_some() {
            return Err(FxfsError::AlreadyExists);
        }
        if !user_logic::fxfs_dirent_capacity_valid(self.dirents.len()) {
            return Err(FxfsError::NoSpace);
        }
        let link_count =
            user_logic::fxfs_link_count_after_link(self.objects[source_index].attrs.link_count)
                .ok_or(FxfsError::NoSpace)?;
        let name = copy_string(name)?;
        try_reserve_vec(&mut self.dirents, 1)?;

        let object_id = self.objects[source_index].object_id;
        self.dirents.push(FxfsDirectoryEntry {
            parent_id,
            name,
            object_id,
        });
        self.sort_dirents();
        self.objects[source_index].attrs.link_count = link_count;
        self.touch_directory(parent_id);
        self.record(FxfsJournalOp::CreateFile, object_id, parent_id, 0);
        self.persist();
        Ok(())
    }

    fn append_file(&mut self, path: &str, data: &[u8]) -> Result<usize, FxfsError> {
        let index = self.resolve_path(path)?;
        if self.objects[index].kind != FxfsNodeKind::File {
            return Err(FxfsError::NotFile);
        }
        if self.objects[index].data.is_empty() {
            if let Some(snapshot) =
                self.host_share_snapshot_for_object(self.objects[index].object_id)
            {
                try_reserve_vec(&mut self.objects[index].data, snapshot.len())?;
                self.objects[index].data.extend_from_slice(snapshot);
            }
        }
        let new_size =
            match user_logic::fxfs_append_size(self.objects[index].data.len(), data.len()) {
                Some(size) if user_logic::fxfs_file_size_valid(size) => size,
                _ => return Err(FxfsError::NoSpace),
            };
        let old_size = self.objects[index].data.len();
        try_reserve_vec(&mut self.objects[index].data, new_size - old_size)?;
        self.objects[index].data.extend_from_slice(data);
        self.touch_file_write(index);
        let object_id = self.objects[index].object_id;
        self.record(
            FxfsJournalOp::AppendFile,
            object_id,
            0,
            self.objects[index].data.len(),
        );
        self.persist();
        Ok(data.len())
    }

    fn truncate_object_index(&mut self, index: usize, size: usize) -> Result<usize, FxfsError> {
        if !user_logic::fxfs_file_size_valid(size) {
            return Err(FxfsError::NoSpace);
        }
        if self.objects[index].kind != FxfsNodeKind::File {
            return Err(FxfsError::NotFile);
        }
        if self.objects[index].data.is_empty() {
            if let Some(snapshot) =
                self.host_share_snapshot_for_object(self.objects[index].object_id)
            {
                try_reserve_vec(&mut self.objects[index].data, snapshot.len())?;
                self.objects[index].data.extend_from_slice(snapshot);
            }
        }
        let old_size = self.objects[index].data.len();
        if size > old_size {
            try_reserve_vec(&mut self.objects[index].data, size - old_size)?;
        }
        self.objects[index].data.resize(size, 0);
        self.touch_file_write(index);
        let object_id = self.objects[index].object_id;
        self.record(FxfsJournalOp::TruncateFile, object_id, 0, size);
        self.persist();
        Ok(size)
    }

    fn truncate_file(&mut self, path: &str, size: usize) -> Result<usize, FxfsError> {
        let index = self.resolve_path(path)?;
        self.truncate_object_index(index, size)
    }

    fn truncate_cursor(&mut self, cursor: FxfsCursor, size: usize) -> Result<usize, FxfsError> {
        let index = self
            .find_object_index(cursor.object_id)
            .ok_or(FxfsError::NotFound)?;
        self.truncate_object_index(index, size)
    }

    fn unlink_file(&mut self, path: &str) -> Result<u64, FxfsError> {
        let shared_relative = fxfs_shared_relative_path(path)
            .filter(|relative| fxfs_host_share_file_exists(relative))
            .map(String::from);
        let index = self.resolve_path(path)?;
        if self.objects[index].kind == FxfsNodeKind::Directory {
            return Err(FxfsError::IsDirectory);
        }
        let object_id = self.objects[index].object_id;
        let (parent_id, name) = self.parent_and_name(path)?;
        let dirent_index = self
            .find_dirent_index(parent_id, name)
            .ok_or(FxfsError::NotFound)?;
        let link_count =
            user_logic::fxfs_link_count_after_unlink(self.objects[index].attrs.link_count)
                .ok_or(FxfsError::StorageCorrupt)?;
        self.dirents.remove(dirent_index);
        self.objects[index].attrs.link_count = link_count;
        self.touch_directory(parent_id);
        self.record(FxfsJournalOp::DeleteFile, object_id, parent_id, 0);
        if let Some(relative) = shared_relative {
            self.remember_host_share_deleted(relative.as_str())?;
        } else if !is_ephemeral_shm_path(path) {
            self.persist();
        }
        Ok(object_id)
    }

    fn delete_file(&mut self, path: &str) -> Result<(), FxfsError> {
        let object_id = self.unlink_file(path)?;
        self.release_unlinked_file(object_id)
    }

    fn release_unlinked_file(&mut self, object_id: u64) -> Result<(), FxfsError> {
        let Some(index) = self.find_object_index(object_id) else {
            return Ok(());
        };
        if !user_logic::fxfs_unlinked_object_reclaimable(self.objects[index].attrs.link_count, 0) {
            return Ok(());
        }
        if self
            .dirents
            .iter()
            .any(|entry| entry.object_id == object_id)
        {
            return Err(FxfsError::StorageCorrupt);
        }
        self.objects.remove(index);
        self.persist();
        Ok(())
    }

    fn remove_object_tree(&mut self, object_id: u64) -> Result<(), FxfsError> {
        let index = self
            .find_object_index(object_id)
            .ok_or(FxfsError::NotFound)?;
        if self.objects[index].kind == FxfsNodeKind::Directory {
            let children: Vec<u64> = self
                .dirents
                .iter()
                .filter(|entry| entry.parent_id == object_id)
                .map(|entry| entry.object_id)
                .collect();
            for child_id in children {
                self.remove_object_tree(child_id)?;
            }
        }

        self.dirents.retain(|entry| entry.object_id != object_id);
        if let Some(index) = self.find_object_index(object_id) {
            self.objects.remove(index);
        }
        Ok(())
    }

    fn clear_dir_contents(&mut self, path: &str) -> Result<(), FxfsError> {
        let dir_id = self.resolve_object_id(path)?;
        let dir_index = self.find_object_index(dir_id).ok_or(FxfsError::NotFound)?;
        if self.objects[dir_index].kind != FxfsNodeKind::Directory {
            return Err(FxfsError::NotDirectory);
        }

        let children: Vec<u64> = self
            .dirents
            .iter()
            .filter(|entry| entry.parent_id == dir_id)
            .map(|entry| entry.object_id)
            .collect();
        for child_id in children {
            self.remove_object_tree(child_id)?;
        }
        self.touch_directory(dir_id);
        self.record(FxfsJournalOp::TruncateFile, dir_id, dir_id, 0);
        Ok(())
    }

    /// Put `/`, `/dev`, and `/dev/shm` back to mode `040755` when a previous
    /// image stored something else. `set_attrs` allows this exact mode and
    /// rejects every other mode on those paths.
    fn restore_locked_directory_modes(&mut self) -> Result<(), FxfsError> {
        for path in ["/", "/dev", "/dev/shm"] {
            let Ok(index) = self.resolve_path(path) else {
                continue;
            };
            if self.objects[index].attrs.mode == user_logic::FXFS_SYSTEM_DIRECTORY_MODE {
                continue;
            }
            let uid = self.objects[index].attrs.uid;
            let gid = self.objects[index].attrs.gid;
            self.set_attrs(path, user_logic::FXFS_SYSTEM_DIRECTORY_MODE, uid, gid)?;
        }
        Ok(())
    }

    fn ensure_dir_tree(&mut self, path: &str) -> Result<(), FxfsError> {
        self.ensure_mounted()?;
        if path == "/" {
            return Ok(());
        }
        if !path.starts_with('/') {
            return Err(FxfsError::InvalidPath);
        }

        let mut current = String::from("/");
        for part in path.split('/').filter(|part| !part.is_empty()) {
            if part == "." || part == ".." {
                return Err(FxfsError::InvalidPath);
            }
            if current.len() > 1 {
                current.push('/');
            }
            current.push_str(part);
            self.create_dir(current.as_str())?;
        }
        Ok(())
    }

    fn host_share_deleted_data(&self) -> Option<&[u8]> {
        let object_id = self.resolve_object_id(FXFS_HOST_SHARE_DELETED_PATH).ok()?;
        let index = self.find_object_index(object_id)?;
        if self.objects[index].kind != FxfsNodeKind::File {
            return None;
        }
        Some(self.objects[index].data.as_slice())
    }

    fn host_share_deleted_contains(&self, relative: &str) -> bool {
        self.host_share_deleted_data()
            .map(|data| fxfs_deleted_data_contains(data, relative))
            .unwrap_or(false)
    }

    fn remember_host_share_deleted(&mut self, relative: &str) -> Result<(), FxfsError> {
        if self.host_share_deleted_contains(relative) {
            return Ok(());
        }

        self.ensure_dir_tree("/config")?;
        let mut data = self
            .host_share_deleted_data()
            .map(|data| data.to_vec())
            .unwrap_or_else(Vec::new);
        if data.last().copied().is_some_and(|byte| byte != b'\n') {
            data.push(b'\n');
        }
        data.extend_from_slice(relative.as_bytes());
        data.push(b'\n');
        if !user_logic::fxfs_file_size_valid(data.len()) {
            return Err(FxfsError::NoSpace);
        }
        self.write_file(FXFS_HOST_SHARE_DELETED_PATH, &data)?;
        Ok(())
    }

    fn install_host_share_without_persist(&mut self) -> Result<(), FxfsError> {
        self.ensure_dir_tree(FXFS_SHARED_ROOT)?;
        let deleted = self
            .host_share_deleted_data()
            .map(|data| data.to_vec())
            .unwrap_or_else(Vec::new);

        for dir in host_share::HOST_SHARE_DIRS {
            let path = fxfs_host_share_path(dir)?;
            self.ensure_dir_tree(path.as_str())?;
        }

        for file in host_share::HOST_SHARE_FILES {
            if fxfs_deleted_data_contains(&deleted, file.path) {
                continue;
            }
            let path = fxfs_host_share_path(file.path)?;
            if let Some(parent) = fxfs_parent_path(path.as_str()) {
                self.ensure_dir_tree(parent.as_str())?;
            }
            if self.exists(path.as_str()) {
                continue;
            }
            let (parent_id, name) = self.parent_and_name(path.as_str())?;
            let object_id = self.create_object(parent_id, name, FxfsNodeKind::File, &[])?;
            if let Some(index) = self.find_object_index(object_id) {
                self.objects[index].attrs.size = file.data.len();
            }
            self.record(
                FxfsJournalOp::CreateFile,
                object_id,
                parent_id,
                file.data.len(),
            );
        }
        Ok(())
    }

    fn host_share_installation_complete(&self) -> bool {
        if !self.host_share_installed {
            return false;
        }

        let deleted = self.host_share_deleted_data();
        for file in host_share::HOST_SHARE_FILES {
            if deleted
                .map(|data| fxfs_deleted_data_contains(data, file.path))
                .unwrap_or(false)
            {
                continue;
            }
            let Ok(path) = fxfs_host_share_path(file.path) else {
                return false;
            };
            return self.resolve_path(path.as_str()).is_ok();
        }
        true
    }

    fn install_host_share(&mut self, force: bool) -> Result<(), FxfsError> {
        self.ensure_mounted()?;
        let block_backed = self.block_backed || drivers::block_ready();
        if !force && self.host_share_installation_complete() {
            if block_backed && !self.block_backed {
                self.block_backed = true;
                self.persist();
            }
            return Ok(());
        }
        let last_sync_ok = self.last_sync_ok;
        let last_storage_error = self.last_storage_error;

        self.block_backed = false;
        let result = self
            .install_host_share_without_persist()
            .and_then(|_| self.migrate_default_vm_configs());
        self.block_backed = block_backed;
        if result.is_ok() {
            self.host_share_installed = true;
            self.persist();
        } else {
            self.last_sync_ok = last_sync_ok;
            self.last_storage_error = last_storage_error;
        }
        result
    }

    fn install_default_configs(&mut self) -> Result<(), FxfsError> {
        self.ensure_dir_tree("/config")?;
        if !self.exists(FXFS_VM_DEMO_PATH) {
            self.write_file(FXFS_VM_DEMO_PATH, FXFS_VM_DEMO_XML)?;
        }
        if !self.exists(FXFS_VM_DEMO2_PATH) {
            self.write_file(FXFS_VM_DEMO2_PATH, FXFS_VM_DEMO2_XML)?;
        }
        Ok(())
    }

    fn migrate_default_vm_configs(&mut self) -> Result<(), FxfsError> {
        let stale_demo2_names = &[FXFS_STALE_PLC_DEMO_NAME, FXFS_STALE_LINUX_DEMO_NAME];
        self.write_file_if_contains(FXFS_VM_DEMO2_PATH, stale_demo2_names, FXFS_VM_DEMO2_XML)?;

        if let Some(data) = fxfs_host_share_file_data(FXFS_SHARED_VM_DEMO2_RELATIVE) {
            self.write_file_if_contains(FXFS_SHARED_VM_DEMO2_PATH, stale_demo2_names, data)?;
        }
        Ok(())
    }

    fn write_file_if_contains(
        &mut self,
        path: &str,
        needles: &[&[u8]],
        replacement: &[u8],
    ) -> Result<(), FxfsError> {
        let index = match self.resolve_path(path) {
            Ok(index) => index,
            Err(FxfsError::NotFound) => return Ok(()),
            Err(err) => return Err(err),
        };
        if self.objects[index].kind != FxfsNodeKind::File {
            return Ok(());
        }
        let data = if self.objects[index].data.is_empty() {
            self.host_share_snapshot_for_object(self.objects[index].object_id)
                .unwrap_or(self.objects[index].data.as_slice())
        } else {
            self.objects[index].data.as_slice()
        };
        if data == replacement {
            return Ok(());
        }
        let should_replace = needles
            .iter()
            .any(|needle| fxfs_bytes_contains(data, needle));
        if should_replace {
            self.write_file(path, replacement)?;
        }
        Ok(())
    }

    fn open_cursor(&self, path: &str) -> Result<FxfsCursor, FxfsError> {
        let index = self.resolve_path(path)?;
        if self.objects[index].kind != FxfsNodeKind::File {
            return Err(FxfsError::NotFile);
        }
        Ok(FxfsCursor {
            object_id: self.objects[index].object_id,
            offset: 0,
        })
    }

    fn seek_cursor(&self, cursor: &mut FxfsCursor, offset: usize) -> Result<usize, FxfsError> {
        let index = self
            .find_object_index(cursor.object_id)
            .ok_or(FxfsError::NotFound)?;
        if self.objects[index].kind != FxfsNodeKind::File {
            return Err(FxfsError::NotFile);
        }
        if !user_logic::fxfs_seek_valid(offset, self.objects[index].attrs.size) {
            return Err(FxfsError::InvalidOffset);
        }
        cursor.offset = offset;
        Ok(cursor.offset)
    }

    fn position_cursor(&self, cursor: &mut FxfsCursor, offset: usize) -> Result<usize, FxfsError> {
        let index = self
            .find_object_index(cursor.object_id)
            .ok_or(FxfsError::NotFound)?;
        if self.objects[index].kind != FxfsNodeKind::File {
            return Err(FxfsError::NotFile);
        }
        if !user_logic::fxfs_file_size_valid(offset) {
            return Err(FxfsError::InvalidOffset);
        }
        cursor.offset = offset;
        Ok(cursor.offset)
    }

    fn cursor_read_from_index(
        &self,
        index: usize,
        object_id: u64,
        offset: usize,
        out: &mut [u8],
    ) -> Result<usize, FxfsError> {
        if self.objects[index].data.is_empty() {
            if let Some(snapshot) = self.host_share_snapshot_for_object(object_id) {
                fxfs_copy_from_data(snapshot, offset, out)
            } else {
                fxfs_copy_from_data(self.objects[index].data.as_slice(), offset, out)
            }
        } else {
            fxfs_copy_from_data(self.objects[index].data.as_slice(), offset, out)
        }
    }

    fn cursor_read_for_mmap(
        &mut self,
        cursor: &mut FxfsCursor,
        out: &mut [u8],
    ) -> Result<usize, FxfsError> {
        let index = self
            .find_object_index(cursor.object_id)
            .ok_or(FxfsError::NotFound)?;
        if self.objects[index].kind != FxfsNodeKind::File {
            return Err(FxfsError::NotFile);
        }
        let len = self.cursor_read_from_index(index, cursor.object_id, cursor.offset, out)?;
        cursor.offset = cursor.offset.saturating_add(len);
        Ok(len)
    }

    fn cursor_mark_mmap_access(&mut self, cursor: FxfsCursor) -> Result<(), FxfsError> {
        let index = self
            .find_object_index(cursor.object_id)
            .ok_or(FxfsError::NotFound)?;
        if self.objects[index].kind != FxfsNodeKind::File {
            return Err(FxfsError::NotFile);
        }
        let attrs = self.objects[index].attrs;
        if attrs.link_count == 0 {
            return Ok(());
        }
        self.touch_file_read(index);
        Ok(())
    }

    fn cursor_read(&mut self, cursor: &mut FxfsCursor, out: &mut [u8]) -> Result<usize, FxfsError> {
        let index = self
            .find_object_index(cursor.object_id)
            .ok_or(FxfsError::NotFound)?;
        if self.objects[index].kind != FxfsNodeKind::File {
            return Err(FxfsError::NotFile);
        }
        let len = self.cursor_read_from_index(index, cursor.object_id, cursor.offset, out)?;
        cursor.offset = cursor.offset.saturating_add(len);
        if len != 0 {
            self.touch_file_read(index);
            let object_id = self.objects[index].object_id;
            self.record(FxfsJournalOp::ReadFile, object_id, 0, len);
        }
        Ok(len)
    }

    fn cursor_write(&mut self, cursor: &mut FxfsCursor, data: &[u8]) -> Result<usize, FxfsError> {
        let index = self
            .find_object_index(cursor.object_id)
            .ok_or(FxfsError::NotFound)?;
        if self.objects[index].kind != FxfsNodeKind::File {
            return Err(FxfsError::NotFile);
        }
        if self.objects[index].data.is_empty() {
            if let Some(snapshot) =
                self.host_share_snapshot_for_object(self.objects[index].object_id)
            {
                try_reserve_vec(&mut self.objects[index].data, snapshot.len())?;
                self.objects[index].data.extend_from_slice(snapshot);
            }
        }
        let new_size = match user_logic::fxfs_write_end(cursor.offset, data.len()) {
            Some(end) if user_logic::fxfs_file_size_valid(end) => end,
            _ => return Err(FxfsError::NoSpace),
        };
        let old_size = self.objects[index].data.len();
        if new_size > old_size {
            try_reserve_vec(&mut self.objects[index].data, new_size - old_size)?;
            self.objects[index].data.resize(new_size, 0);
        }
        let end = cursor.offset + data.len();
        self.objects[index].data[cursor.offset..end].copy_from_slice(data);
        cursor.offset = end;
        self.touch_file_write(index);
        let object_id = self.objects[index].object_id;
        self.record(
            FxfsJournalOp::WriteFile,
            object_id,
            0,
            self.objects[index].data.len(),
        );
        self.persist();
        Ok(data.len())
    }

    fn read_file_at(
        &mut self,
        path: &str,
        offset: usize,
        out: &mut [u8],
    ) -> Result<usize, FxfsError> {
        let mut cursor = self.open_cursor(path)?;
        self.seek_cursor(&mut cursor, offset)?;
        self.cursor_read(&mut cursor, out)
    }

    fn read_file(&mut self, path: &str, out: &mut [u8]) -> Result<usize, FxfsError> {
        self.read_file_at(path, 0, out)
    }

    fn attrs_with_object_id(&mut self, path: &str) -> Result<(u64, FxfsAttributes), FxfsError> {
        let index = self.resolve_path(path)?;
        Ok((self.objects[index].object_id, self.objects[index].attrs))
    }

    fn cursor_attrs(&mut self, cursor: FxfsCursor) -> Result<FxfsAttributes, FxfsError> {
        let index = self
            .objects
            .iter()
            .position(|object| object.object_id == cursor.object_id)
            .ok_or(FxfsError::NotFound)?;
        Ok(self.objects[index].attrs)
    }

    fn attrs(&mut self, path: &str) -> Result<FxfsAttributes, FxfsError> {
        self.attrs_with_object_id(path).map(|(_, attrs)| attrs)
    }

    fn set_attrs(
        &mut self,
        path: &str,
        mode: u32,
        uid: u32,
        gid: u32,
    ) -> Result<FxfsAttributes, FxfsError> {
        // `/`, `/dev`, and `/dev/shm` are kernel-owned. A caller with no
        // credential check (the syscall fuzzer's direct setattr) must not
        // widen them. The mode is stored on the inode and the next full-image
        // persist, including `sync` while ordinary persists are suspended,
        // writes it to the block device.
        if !user_logic::fxfs_system_directory_mode_change_allowed(path, mode) {
            return Err(FxfsError::PermissionDenied);
        }
        let index = self.resolve_path(path)?;
        let sequence = self.next_sequence();
        self.objects[index].attrs.mode = mode;
        self.objects[index].attrs.uid = uid;
        self.objects[index].attrs.gid = gid;
        self.objects[index].attrs.modified_at = sequence;
        self.objects[index].attrs.accessed_at = sequence;
        let object_id = self.objects[index].object_id;
        let size = self.objects[index].attrs.size;
        self.record(FxfsJournalOp::SetAttributes, object_id, 0, size);
        if !is_ephemeral_shm_path(path) {
            self.persist();
        }
        Ok(self.objects[index].attrs)
    }

    /// Change mode, owner, or timestamps on an existing inode and persist the
    /// same way as `set_attrs`. `None` leaves that field alone. A mode or
    /// owner change that does not supply `modified_at` bumps it so `stat`
    /// ctime moves. `/`, `/dev`, and `/dev/shm` still refuse any mode other
    /// than `040755`, and refuse a different owner.
    fn patch_attrs(
        &mut self,
        path: &str,
        mode: Option<u32>,
        uid: Option<u32>,
        gid: Option<u32>,
        accessed_at: Option<u64>,
        modified_at: Option<u64>,
    ) -> Result<FxfsAttributes, FxfsError> {
        let index = self.resolve_path(path)?;
        let current = self.objects[index].attrs;
        let new_mode = mode.unwrap_or(current.mode);
        let new_uid = uid.unwrap_or(current.uid);
        let new_gid = gid.unwrap_or(current.gid);
        if !user_logic::fxfs_system_directory_mode_change_allowed(path, new_mode) {
            return Err(FxfsError::PermissionDenied);
        }
        if user_logic::fxfs_system_directory_mode_locked(path)
            && (new_uid != current.uid || new_gid != current.gid)
        {
            return Err(FxfsError::PermissionDenied);
        }
        let owner_or_mode_changed =
            new_mode != current.mode || new_uid != current.uid || new_gid != current.gid;
        let sequence = if owner_or_mode_changed && modified_at.is_none() {
            Some(self.next_sequence())
        } else {
            modified_at
        };
        self.objects[index].attrs.mode = new_mode;
        self.objects[index].attrs.uid = new_uid;
        self.objects[index].attrs.gid = new_gid;
        if let Some(accessed_at) = accessed_at {
            self.objects[index].attrs.accessed_at = accessed_at;
        }
        if let Some(modified_at) = sequence {
            self.objects[index].attrs.modified_at = modified_at;
        }
        if owner_or_mode_changed || accessed_at.is_some() || modified_at.is_some() {
            let object_id = self.objects[index].object_id;
            let size = self.objects[index].attrs.size;
            self.record(FxfsJournalOp::SetAttributes, object_id, 0, size);
            if !is_ephemeral_shm_path(path) {
                self.persist();
            }
        }
        Ok(self.objects[index].attrs)
    }

    fn exists(&mut self, path: &str) -> bool {
        self.resolve_path(path).is_ok()
    }

    fn entries(&self, path: &str) -> Result<Vec<FxfsDirEntry>, FxfsError> {
        let parent_id = self.resolve_object_id(path)?;
        let parent_index = self
            .find_object_index(parent_id)
            .ok_or(FxfsError::NotFound)?;
        if self.objects[parent_index].kind != FxfsNodeKind::Directory {
            return Err(FxfsError::NotDirectory);
        }

        let mut entries = Vec::new();
        for dirent in self
            .dirents
            .iter()
            .filter(|entry| entry.parent_id == parent_id)
        {
            if let Some(index) = self.find_object_index(dirent.object_id) {
                let object = &self.objects[index];
                entries.push(FxfsDirEntry {
                    object_id: object.object_id,
                    kind: object.kind,
                    attrs: object.attrs,
                    size: object.attrs.size,
                    name: dirent.name.clone(),
                });
            }
        }
        Ok(entries)
    }

    fn replay_journal(&mut self) -> Result<usize, FxfsError> {
        self.ensure_mounted()?;
        let journal = self.journal.clone();
        let mut replayed = 0usize;
        for record in &journal {
            if let Some(index) = self.find_object_index(record.object_id) {
                match record.op {
                    FxfsJournalOp::CreateDir | FxfsJournalOp::CreateFile => {
                        self.objects[index].attrs.created_at = record.sequence;
                        self.objects[index].attrs.modified_at = record.sequence;
                    }
                    FxfsJournalOp::DeleteFile => {}
                    FxfsJournalOp::WriteFile
                    | FxfsJournalOp::AppendFile
                    | FxfsJournalOp::TruncateFile => {
                        self.objects[index].attrs.size = self.objects[index].data.len();
                        self.objects[index].attrs.modified_at = record.sequence;
                    }
                    FxfsJournalOp::ReadFile | FxfsJournalOp::Lookup => {
                        self.objects[index].attrs.accessed_at = record.sequence;
                    }
                    FxfsJournalOp::SetAttributes => {
                        self.objects[index].attrs.modified_at = record.sequence;
                    }
                    FxfsJournalOp::Mount | FxfsJournalOp::Replay => {}
                }
                replayed = replayed.saturating_add(1);
            }
        }
        self.replayed_records = replayed;
        self.record(
            FxfsJournalOp::Replay,
            FXFS_ROOT_OBJECT_ID,
            FXFS_ROOT_OBJECT_ID,
            replayed,
        );
        self.persist();
        Ok(replayed)
    }

    fn stats(&self) -> FxfsStats {
        let mut directories = 0usize;
        let mut files = 0usize;
        let mut bytes = 0usize;
        for object in &self.objects {
            match object.kind {
                FxfsNodeKind::Directory => directories = directories.saturating_add(1),
                FxfsNodeKind::File => {
                    files = files.saturating_add(1);
                    bytes = bytes.saturating_add(object.attrs.size);
                }
            }
        }
        FxfsStats {
            mounted: self.mounted,
            block_backed: self.block_backed,
            last_sync_ok: self.last_sync_ok,
            last_storage_error: self.last_storage_error,
            block_bytes: drivers::block_capacity(),
            storage_slots: fxfs_storage_layout()
                .map(|(slot_count, _)| slot_count)
                .unwrap_or(0),
            active_slot: self.active_slot,
            slot_bytes: fxfs_storage_layout()
                .map(|(_, slot_size)| slot_size)
                .unwrap_or(0),
            nodes: self.objects.len(),
            directories,
            files,
            dir_entries: self.dirents.len(),
            bytes,
            journal_records: self.journal.len(),
            replayed_records: self.replayed_records,
            sequence: self.sequence,
        }
    }
}

impl Drop for FxfsPersistGuard {
    fn drop(&mut self) {
        if self.active {
            state().resume_persist();
            self.active = false;
        }
    }
}

static mut FXFS_STATE: Option<FxfsState> = None;

fn state() -> &'static mut FxfsState {
    unsafe {
        if FXFS_STATE.is_none() {
            FXFS_STATE = Some(FxfsState::new());
        }
        FXFS_STATE.as_mut().unwrap()
    }
}

pub fn init() -> bool {
    state().mount().is_ok()
}

pub fn init_error() -> Option<&'static str> {
    if init() {
        None
    } else {
        Some(
            state()
                .last_storage_error
                .map(FxfsError::as_str)
                .unwrap_or("mount"),
        )
    }
}

pub fn stats() -> FxfsStats {
    state().stats()
}

pub fn exists(path: &str) -> bool {
    state().exists(path)
}

pub fn create_dir(path: &str) -> Result<u64, FxfsError> {
    state().create_dir(path)
}

pub fn write_file(path: &str, data: &[u8]) -> Result<usize, FxfsError> {
    state().write_file(path, data)
}

pub fn link_file(old_path: &str, new_path: &str) -> Result<(), FxfsError> {
    state().link_file(old_path, new_path)
}

pub fn append_file(path: &str, data: &[u8]) -> Result<usize, FxfsError> {
    state().append_file(path, data)
}

pub fn truncate_file(path: &str, size: usize) -> Result<usize, FxfsError> {
    state().truncate_file(path, size)
}

pub fn truncate_cursor(cursor: FxfsCursor, size: usize) -> Result<usize, FxfsError> {
    state().truncate_cursor(cursor, size)
}

pub fn delete_file(path: &str) -> Result<(), FxfsError> {
    state().delete_file(path)
}

pub fn unlink_file(path: &str) -> Result<u64, FxfsError> {
    state().unlink_file(path)
}

pub fn release_unlinked_file(object_id: u64) -> Result<(), FxfsError> {
    state().release_unlinked_file(object_id)
}

pub fn suspend_persist() -> FxfsPersistGuard {
    state().suspend_persist();
    FxfsPersistGuard { active: true }
}

pub fn forget_pending_persist() {
    state().forget_pending_persist();
}

pub fn force_persist() -> Result<(), FxfsError> {
    state().force_persist()
}

pub fn flush_persist() {
    let _ = force_persist();
}

pub fn ensure_host_share() -> Result<(), FxfsError> {
    let state = state();
    if !state.mounted {
        state.mount()?;
    }
    state.install_host_share(false)
}

pub fn mount_host_share() -> Result<(), FxfsError> {
    state().install_host_share(true)
}

pub fn read_file(path: &str, out: &mut [u8]) -> Result<usize, FxfsError> {
    state().read_file(path, out)
}

pub fn read_file_at(path: &str, offset: usize, out: &mut [u8]) -> Result<usize, FxfsError> {
    state().read_file_at(path, offset, out)
}

pub fn open_cursor(path: &str) -> Result<FxfsCursor, FxfsError> {
    state().open_cursor(path)
}

pub fn seek_cursor(cursor: &mut FxfsCursor, offset: usize) -> Result<usize, FxfsError> {
    state().seek_cursor(cursor, offset)
}

pub fn position_cursor(cursor: &mut FxfsCursor, offset: usize) -> Result<usize, FxfsError> {
    state().position_cursor(cursor, offset)
}

pub fn cursor_read(cursor: &mut FxfsCursor, out: &mut [u8]) -> Result<usize, FxfsError> {
    state().cursor_read(cursor, out)
}

pub fn cursor_read_for_mmap(cursor: &mut FxfsCursor, out: &mut [u8]) -> Result<usize, FxfsError> {
    state().cursor_read_for_mmap(cursor, out)
}

pub fn cursor_mark_mmap_access(cursor: FxfsCursor) -> Result<(), FxfsError> {
    state().cursor_mark_mmap_access(cursor)
}

pub fn cursor_write(cursor: &mut FxfsCursor, data: &[u8]) -> Result<usize, FxfsError> {
    state().cursor_write(cursor, data)
}

pub fn attrs(path: &str) -> Result<FxfsAttributes, FxfsError> {
    state().attrs(path)
}

pub fn attrs_with_object_id(path: &str) -> Result<(u64, FxfsAttributes), FxfsError> {
    state().attrs_with_object_id(path)
}

pub fn cursor_attrs(cursor: FxfsCursor) -> Result<FxfsAttributes, FxfsError> {
    state().cursor_attrs(cursor)
}

pub fn set_attrs(path: &str, mode: u32, uid: u32, gid: u32) -> Result<FxfsAttributes, FxfsError> {
    state().set_attrs(path, mode, uid, gid)
}

pub fn patch_attrs(
    path: &str,
    mode: Option<u32>,
    uid: Option<u32>,
    gid: Option<u32>,
    accessed_at: Option<u64>,
    modified_at: Option<u64>,
) -> Result<FxfsAttributes, FxfsError> {
    state().patch_attrs(path, mode, uid, gid, accessed_at, modified_at)
}

pub fn entries(path: &str) -> Result<Vec<FxfsDirEntry>, FxfsError> {
    state().entries(path)
}

pub fn replay_journal() -> Result<usize, FxfsError> {
    state().replay_journal()
}

pub fn smoke_test() -> bool {
    if !init() {
        return false;
    }
    if !exists("/pkg/bin/component_manager") || !exists("/pkg/bin/fxfs") {
        return false;
    }
    if write_file("/data/smoke.txt", b"fxfs-smoke").is_err() {
        return false;
    }
    if append_file("/data/smoke.txt", b"-append").is_err() {
        return false;
    }
    if truncate_file("/data/smoke.txt", 10).is_err() {
        return false;
    }
    let mut out = [0u8; 10];
    if read_file("/data/smoke.txt", &mut out).ok() != Some(10) || out != *b"fxfs-smoke" {
        return false;
    }
    let attrs = match attrs("/data/smoke.txt") {
        Ok(attrs) => attrs,
        Err(_) => return false,
    };
    if attrs.size != 10 || attrs.link_count != FXFS_FILE_LINK_COUNT {
        return false;
    }
    if write_file("/shared/smros-copy-persist.txt", b"shared-copy").is_err() {
        return false;
    }
    flush_persist();
    let mut shared_out = [0u8; 11];
    if read_file("/shared/smros-copy-persist.txt", &mut shared_out).ok() != Some(11)
        || shared_out != *b"shared-copy"
    {
        return false;
    }
    let mut cursor = match open_cursor("/data/smoke.txt") {
        Ok(cursor) => cursor,
        Err(_) => return false,
    };
    if seek_cursor(&mut cursor, 5).ok() != Some(5) {
        return false;
    }
    let mut tail = [0u8; 5];
    if cursor_read(&mut cursor, &mut tail).ok() != Some(5) || tail != *b"smoke" {
        return false;
    }
    replay_journal().is_ok()
}
