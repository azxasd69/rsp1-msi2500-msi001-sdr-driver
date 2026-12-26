// An installer may register a user-writable directory under HKLM. For an
// elevated panel, accept an additional versioned installation only when its
// owner and write access are restricted to Administrators / LocalSystem.
// Reject unknown ACE types and reparse points rather than guessing their effect.
pub(super) fn protected_install(path: &std::path::Path) -> bool {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Foundation::{GENERIC_ALL, GENERIC_WRITE};
    use windows_sys::Win32::Security::{
        GetAce, GetFileSecurityW, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner,
        IsWellKnownSid, WinBuiltinAdministratorsSid, WinLocalSystemSid, ACCESS_ALLOWED_ACE,
        ACE_HEADER, ACL, DACL_SECURITY_INFORMATION, INHERIT_ONLY_ACE, OWNER_SECURITY_INFORMATION,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        DELETE, FILE_APPEND_DATA, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DELETE_CHILD,
        FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA, FILE_WRITE_EA, WRITE_DAC, WRITE_OWNER,
    };

    if !path.is_file() {
        return false;
    }
    let trusted = |sid: *mut c_void| unsafe {
        !sid.is_null()
            && (IsWellKnownSid(sid, WinBuiltinAdministratorsSid) != 0
                || IsWellKnownSid(sid, WinLocalSystemSid) != 0)
    };
    let mut buffer = vec![0u32; 1024];
    // Check the file, the dependency directory and ancestors up to the volume.
    for item in path.ancestors().take_while(|part| part.parent().is_some()) {
        let Ok(meta) = item.symlink_metadata() else {
            return false;
        };
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return false;
        }
        let name: Vec<_> = item.as_os_str().encode_wide().chain([0]).collect();
        let mut size = 0;
        let mut descriptor;
        // GetFileSecurityW supplies the self-relative descriptor and the pointers
        // returned below live only until the next iteration reuses the buffer.
        unsafe {
            loop {
                descriptor = buffer.as_mut_ptr().cast();
                let capacity = (buffer.len() * 4) as u32;
                if GetFileSecurityW(
                    name.as_ptr(),
                    OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                    descriptor,
                    capacity,
                    &mut size,
                ) != 0
                {
                    break;
                }
                if size <= capacity || size > 65536 {
                    return false;
                }
                buffer.resize((size as usize).div_ceil(4), 0);
            }
            let mut owner = std::ptr::null_mut();
            let mut defaulted = 0;
            let mut present = 0;
            let mut acl: *mut ACL = std::ptr::null_mut();
            if GetSecurityDescriptorOwner(descriptor, &mut owner, &mut defaulted) == 0
                || !trusted(owner)
                || GetSecurityDescriptorDacl(descriptor, &mut present, &mut acl, &mut defaulted)
                    == 0
                || present == 0
                || acl.is_null()
            {
                return false;
            }
            for index in 0..(*acl).AceCount {
                let mut ace = std::ptr::null_mut();
                if GetAce(acl, index.into(), &mut ace) == 0 || ace.is_null() {
                    return false;
                }
                let header = &*ace.cast::<ACE_HEADER>();
                if u32::from(header.AceFlags) & INHERIT_ONLY_ACE != 0 || header.AceType == 1 {
                    continue; // inherit-only or denied
                }
                if header.AceType != 0 {
                    return false;
                }
                let allowed = ace.cast::<ACCESS_ALLOWED_ACE>();
                // Generic write/all, delete, change ACL/owner, delete child,
                // write attributes/EA. Directory creation matters for DLL search.
                let mut writes = GENERIC_WRITE
                    | GENERIC_ALL
                    | DELETE
                    | WRITE_DAC
                    | WRITE_OWNER
                    | FILE_DELETE_CHILD
                    | FILE_WRITE_ATTRIBUTES
                    | FILE_WRITE_EA;
                if item == path || item == path.parent().unwrap_or(path) {
                    writes |= FILE_WRITE_DATA | FILE_APPEND_DATA;
                }
                if (*allowed).Mask & writes != 0
                    && !trusted(std::ptr::addr_of_mut!((*allowed).SidStart).cast())
                {
                    return false;
                }
            }
        }
    }
    true
}
