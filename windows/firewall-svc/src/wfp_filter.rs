use crate::win::{check, wide};
use claude_shield_fw::wfp_rules::WfpRuleDescriptor;
use std::{collections::BTreeMap, net::IpAddr, ptr::null_mut, slice};
use windows_sys::{core::GUID, Win32::NetworkManagement::WindowsFilteringPlatform::*};

pub const CLAUDE_SHIELD_PROVIDER_GUID: GUID =
    GUID::from_u128(0x9196483c_3e57_426e_82df_6cbabdf0187d);
pub const CLAUDE_SHIELD_SUBLAYER_GUID: GUID =
    GUID::from_u128(0x57bc8df1_bead_4587_a2d5_80ba66bd3995);

pub fn same(a: &GUID, b: &GUID) -> bool {
    (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
}

// Only owns output allocations from Fwpm* APIs, never nested pointers.
pub struct Memory<T>(pub *mut T);
impl<T> Drop for Memory<T> {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { FwpmFreeMemory0((&mut self.0 as *mut *mut T).cast()) };
        }
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Condition {
    Protocol(u8),
    Port(u16),
    V4(u32, u32),
    V6([u8; 16], u8),
    Interface(u64),
    App(Vec<u8>),
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Filter {
    weight: u8,
    permit: bool,
    v6: bool,
    conditions: Vec<Condition>,
}

impl Filter {
    pub fn planned(
        rule: &WfpRuleDescriptor,
        apps: &mut BTreeMap<String, Vec<u8>>,
    ) -> Result<Self, String> {
        let mut conditions = Vec::new();
        if let Some((ip, prefix)) = rule.network {
            conditions.push(match ip {
                IpAddr::V4(ip) => {
                    let mask = if prefix == 0 {
                        0
                    } else {
                        u32::MAX.checked_shl(32u32.saturating_sub(u32::from(prefix))).unwrap_or(0)
                    };
                    Condition::V4(ip.into(), mask)
                }
                IpAddr::V6(ip) => Condition::V6(ip.octets(), prefix),
            });
        }
        if let Some((proto, port)) = rule.transport {
            conditions.extend([Condition::Protocol(proto), Condition::Port(port)]);
        }
        if let Some(luid) = rule.interface {
            conditions.push(Condition::Interface(luid));
        }
        if let Some(path) = &rule.application {
            if !apps.contains_key(path) {
                let mut blob = Memory(null_mut());
                unsafe {
                    check(FwpmGetAppIdFromFileName0(wide(path).as_ptr(), &mut blob.0))?;
                    apps.insert(
                        path.clone(),
                        blob_bytes(blob.0).ok_or("无效的代理程序标识")?,
                    );
                }
            }
            conditions.push(Condition::App(apps[path].clone()));
        }
        conditions.sort();
        Ok(Self {
            weight: rule.weight,
            permit: rule.permit,
            v6: rule.ipv6,
            conditions,
        })
    }

    pub fn add(
        &self,
        engine: windows_sys::Win32::Foundation::HANDLE,
        name: &str,
    ) -> Result<(), String> {
        let mut v4 = FWP_V4_ADDR_AND_MASK::default();
        let mut v6 = FWP_V6_ADDR_AND_MASK::default();
        let mut blob = FWP_BYTE_BLOB::default();
        let mut luid = 0;
        let mut conditions = Vec::new();
        // Each condition kind occurs at most once. Backing storage lives through FilterAdd.
        for cond in &self.conditions {
            use FWP_CONDITION_VALUE0_0 as Value;
            let (field, ty, value) = match cond {
                Condition::Protocol(p) => {
                    (FWPM_CONDITION_IP_PROTOCOL, FWP_UINT8, Value { uint8: *p })
                }
                Condition::Port(p) => (
                    FWPM_CONDITION_IP_REMOTE_PORT,
                    FWP_UINT16,
                    Value { uint16: *p },
                ),
                Condition::V4(addr, mask) => {
                    v4.addr = *addr;
                    v4.mask = *mask;
                    (
                        FWPM_CONDITION_IP_REMOTE_ADDRESS,
                        FWP_V4_ADDR_MASK,
                        Value {
                            v4AddrMask: &mut v4,
                        },
                    )
                }
                Condition::V6(addr, prefix) => {
                    v6.addr = *addr;
                    v6.prefixLength = *prefix;
                    (
                        FWPM_CONDITION_IP_REMOTE_ADDRESS,
                        FWP_V6_ADDR_MASK,
                        Value {
                            v6AddrMask: &mut v6,
                        },
                    )
                }
                Condition::App(bytes) => {
                    blob.size = bytes.len() as u32;
                    blob.data = bytes.as_ptr().cast_mut();
                    (
                        FWPM_CONDITION_ALE_APP_ID,
                        FWP_BYTE_BLOB_TYPE,
                        Value {
                            byteBlob: &mut blob,
                        },
                    )
                }
                Condition::Interface(value) => {
                    luid.clone_from(value);
                    (
                        FWPM_CONDITION_IP_LOCAL_INTERFACE,
                        FWP_UINT64,
                        Value { uint64: &mut luid },
                    )
                }
            };
            conditions.push(FWPM_FILTER_CONDITION0 {
                fieldKey: field,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: ty,
                    Anonymous: value,
                },
            });
        }
        let mut provider = CLAUDE_SHIELD_PROVIDER_GUID;
        let mut name = wide(name);
        let mut weight = u64::from(self.weight);
        let filter = FWPM_FILTER0 {
            displayData: FWPM_DISPLAY_DATA0 {
                name: name.as_mut_ptr(),
                description: null_mut(),
            },
            flags: FWPM_FILTER_FLAG_PERSISTENT,
            providerKey: &mut provider,
            subLayerKey: CLAUDE_SHIELD_SUBLAYER_GUID,
            layerKey: if self.v6 {
                FWPM_LAYER_ALE_AUTH_CONNECT_V6
            } else {
                FWPM_LAYER_ALE_AUTH_CONNECT_V4
            },
            weight: FWP_VALUE0 {
                r#type: FWP_UINT64,
                Anonymous: FWP_VALUE0_0 {
                    uint64: &mut weight,
                },
            },
            action: FWPM_ACTION0 {
                r#type: if self.permit {
                    FWP_ACTION_PERMIT
                } else {
                    FWP_ACTION_BLOCK
                },
                ..Default::default()
            },
            numFilterConditions: conditions.len() as u32,
            filterCondition: if conditions.is_empty() {
                null_mut()
            } else {
                conditions.as_mut_ptr()
            },
            ..Default::default()
        };
        unsafe { check(FwpmFilterAdd0(engine, &filter, null_mut(), null_mut())) }
    }

    // Decode live policy, not its display name, ID, or a cached hash. Any unknown
    // action, flag, field, condition operator or value type invalidates the proof.
    pub unsafe fn live(f: &FWPM_FILTER0) -> Option<Self> {
        if !same(f.providerKey.as_ref()?, &CLAUDE_SHIELD_PROVIDER_GUID)
            || f.flags & !FWPM_FILTER_FLAG_INDEXED != FWPM_FILTER_FLAG_PERSISTENT
            || f.weight.r#type != FWP_UINT64
            || f.numFilterConditions > 4
            || (f.numFilterConditions != 0 && f.filterCondition.is_null())
        {
            return None;
        }
        let v6 = same(&f.layerKey, &FWPM_LAYER_ALE_AUTH_CONNECT_V6);
        if !v6 && !same(&f.layerKey, &FWPM_LAYER_ALE_AUTH_CONNECT_V4) {
            return None;
        }
        let permit = match f.action.r#type {
            FWP_ACTION_PERMIT => true,
            FWP_ACTION_BLOCK => false,
            _ => return None,
        };
        let weight = (*f.weight.Anonymous.uint64.as_ref()?).try_into().ok()?;
        let mut conditions = Vec::new();
        for i in 0..f.numFilterConditions as usize {
            let c = f.filterCondition.add(i).as_ref()?;
            if c.matchType != FWP_MATCH_EQUAL {
                return None;
            }
            let val = c.conditionValue.Anonymous;
            let (field, condition) = match c.conditionValue.r#type {
                FWP_UINT8 => (FWPM_CONDITION_IP_PROTOCOL, Condition::Protocol(val.uint8)),
                FWP_UINT16 => (FWPM_CONDITION_IP_REMOTE_PORT, Condition::Port(val.uint16)),
                FWP_UINT64 => (
                    FWPM_CONDITION_IP_LOCAL_INTERFACE,
                    Condition::Interface(*val.uint64.as_ref()?),
                ),
                FWP_V4_ADDR_MASK => {
                    let v = val.v4AddrMask.as_ref()?;
                    (
                        FWPM_CONDITION_IP_REMOTE_ADDRESS,
                        Condition::V4(v.addr, v.mask),
                    )
                }
                FWP_V6_ADDR_MASK => {
                    let v = val.v6AddrMask.as_ref()?;
                    (
                        FWPM_CONDITION_IP_REMOTE_ADDRESS,
                        Condition::V6(v.addr, v.prefixLength),
                    )
                }
                FWP_BYTE_BLOB_TYPE => (
                    FWPM_CONDITION_ALE_APP_ID,
                    Condition::App(blob_bytes(val.byteBlob)?),
                ),
                _ => return None,
            };
            if !same(&c.fieldKey, &field) {
                return None;
            }
            conditions.push(condition);
        }
        conditions.sort();
        Some(Self {
            weight,
            permit,
            v6,
            conditions,
        })
    }
}

unsafe fn blob_bytes(blob: *const FWP_BYTE_BLOB) -> Option<Vec<u8>> {
    let b = blob.as_ref()?;
    if b.data.is_null() || b.size == 0 || b.size > 65536 {
        return None;
    }
    Some(slice::from_raw_parts(b.data, b.size as usize).to_vec())
}
