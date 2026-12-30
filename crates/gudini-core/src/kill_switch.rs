//! Dynamic WFP session owned by Gudini (or its service), independent of sing-box.
use crate::{
    GudiniError, Result, cores::CoreBinaryKind, protocols::codegen_singbox::TUN_INTERFACE_NAME,
};
use std::{
    mem::zeroed,
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::HANDLE,
        NetworkManagement::{
            IpHelper::ConvertInterfaceAliasToLuid, Ndis::NET_LUID_LH, WindowsFilteringPlatform::*,
        },
    },
    core::GUID,
};

pub struct KillSwitch(usize);

impl Drop for KillSwitch {
    fn drop(&mut self) {
        // Closing the engine removes this session's sublayer and filters together.
        unsafe {
            FwpmEngineClose0(self.0 as HANDLE);
        }
    }
}

fn check(code: u32) -> Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(GudiniError::CoreLaunch(format!(
            "Kill Switch недоступен. Ошибка Windows 0x{code:08X}."
        )))
    }
}

impl KillSwitch {
    pub async fn arm(dir: &Path, cores: &[CoreBinaryKind]) -> Result<Self> {
        let name: Vec<u16> = TUN_INTERFACE_NAME.encode_utf16().chain([0]).collect();
        for _ in 0..80 {
            let mut luid = NET_LUID_LH { Value: 0 };
            // SAFETY: name is terminated, luid writable for the entire call.
            if unsafe { ConvertInterfaceAliasToLuid(name.as_ptr(), &mut luid) } == 0 {
                return Self::install(dir, cores, unsafe { luid.Value });
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        Err(GudiniError::CoreLaunch(
            "Kill Switch не нашёл интерфейс Gudini.".into(),
        ))
    }

    fn install(dir: &Path, cores: &[CoreBinaryKind], mut luid: u64) -> Result<Self> {
        // WFP copies filter data during Add. All referenced buffers live until then.
        unsafe {
            let mut session: FWPM_SESSION0 = zeroed();
            session.flags = FWPM_SESSION_FLAG_DYNAMIC;
            session.txnWaitTimeoutInMSec = 3000;
            let mut engine = null_mut();
            check(FwpmEngineOpen0(null(), 10, null(), &session, &mut engine))?;
            let guard = Self(engine as usize);
            check(FwpmTransactionBegin0(engine, 0))?;
            let mut label: Vec<u16> = "Gudini Kill Switch".encode_utf16().chain([0]).collect();
            let mut sub: FWPM_SUBLAYER0 = zeroed();
            sub.subLayerKey = GUID::from_u128(uuid::Uuid::new_v4().as_u128());
            sub.displayData.name = label.as_mut_ptr();
            sub.weight = 0x8000;
            check(FwpmSubLayerAdd0(engine, &sub, null_mut()))?;
            for layer in [
                FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                FWPM_LAYER_ALE_AUTH_CONNECT_V6,
            ] {
                // Soft permits in our own sublayer never override other firewall blocks.
                let add = |mut condition: Option<FWPM_FILTER_CONDITION0>| {
                    let mut f: FWPM_FILTER0 = zeroed();
                    f.displayData = sub.displayData;
                    f.layerKey = layer;
                    f.subLayerKey = sub.subLayerKey;
                    f.weight.r#type = FWP_UINT8;
                    if let Some(c) = condition.as_mut() {
                        f.weight.Anonymous.uint8 = 12;
                        f.action.r#type = FWP_ACTION_PERMIT;
                        f.numFilterConditions = 1;
                        f.filterCondition = c;
                    } else {
                        f.weight.Anonymous.uint8 = 1;
                        f.action.r#type = FWP_ACTION_BLOCK;
                    }
                    check(FwpmFilterAdd0(engine, &f, null_mut(), null_mut()))
                };
                let mut c: FWPM_FILTER_CONDITION0 = zeroed();
                c.fieldKey = FWPM_CONDITION_FLAGS;
                c.matchType = FWP_MATCH_FLAGS_ALL_SET;
                c.conditionValue.r#type = FWP_UINT32;
                c.conditionValue.Anonymous.uint32 = FWP_CONDITION_FLAG_IS_LOOPBACK;
                add(Some(c))?;
                c.fieldKey = FWPM_CONDITION_IP_LOCAL_INTERFACE;
                c.matchType = FWP_MATCH_EQUAL;
                c.conditionValue.r#type = FWP_UINT64;
                c.conditionValue.Anonymous.uint64 = &mut luid;
                add(Some(c))?;
                for kind in cores {
                    let file: Vec<u16> = dir
                        .join(kind.file_name())
                        .as_os_str()
                        .encode_wide()
                        .chain([0])
                        .collect();
                    let mut id = null_mut();
                    check(FwpmGetAppIdFromFileName0(file.as_ptr(), &mut id))?;
                    c.fieldKey = FWPM_CONDITION_ALE_APP_ID;
                    c.conditionValue.r#type = FWP_BYTE_BLOB_TYPE;
                    c.conditionValue.Anonymous.byteBlob = id;
                    let result = add(Some(c));
                    let mut raw = id.cast();
                    FwpmFreeMemory0(&mut raw);
                    result?;
                }
                add(None)?;
            }
            check(FwpmTransactionCommit0(engine))?;
            Ok(guard)
        }
    }
}
