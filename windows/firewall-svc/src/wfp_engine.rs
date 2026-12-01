use crate::{
    wfp_filter::{
        same, Filter, Memory, CLAUDE_SHIELD_PROVIDER_GUID as PROVIDER,
        CLAUDE_SHIELD_SUBLAYER_GUID as SUBLAYER,
    },
    win::{check, wide},
};
use claude_shield_fw::{
    protocol::verified,
    wfp_rules::{build_rule_plan, WfpRuleSpec},
};
use std::{
    collections::BTreeMap,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*, NetworkManagement::WindowsFilteringPlatform::*, System::Rpc::RPC_C_AUTHN_WINNT,
};

pub struct Engine(HANDLE);
impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            FwpmEngineClose0(self.0);
        }
    }
}
struct Enumeration(HANDLE, HANDLE);
impl Drop for Enumeration {
    fn drop(&mut self) {
        unsafe {
            FwpmFilterDestroyEnumHandle0(self.0, self.1);
        }
    }
}
struct Transaction(HANDLE);
impl Drop for Transaction {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                FwpmTransactionAbort0(self.0);
            }
        }
    }
}

pub struct Proof {
    pub registered: bool,
    pub count: usize,
    pub verified: bool,
}
impl Engine {
    pub fn open() -> Result<Self, String> {
        let mut handle = null_mut();
        let session = FWPM_SESSION0 {
            txnWaitTimeoutInMSec: 5000,
            ..Default::default()
        };
        unsafe {
            check(FwpmEngineOpen0(
                null(),
                RPC_C_AUTHN_WINNT,
                null(),
                &session,
                &mut handle,
            ))?;
        }
        Ok(Self(handle))
    }
    pub fn transaction<T>(
        &self,
        read_only: bool,
        op: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        unsafe {
            check(FwpmTransactionBegin0(
                self.0,
                if read_only { FWPM_TXN_READ_ONLY } else { 0 },
            ))?;
        }
        let mut guard = Transaction(self.0);
        let value = op()?;
        unsafe {
            check(FwpmTransactionCommit0(self.0))?;
        }
        guard.0 = null_mut();
        Ok(value)
    }

    // WFP rejects a non-null enum template with a zero layerKey (FWP_E_LAYER_NOT_FOUND).
    // Enumerate with a null template across all layers first (catches foreign-layer filters in our
    // sublayer), then also scan our V4/V6 layers with INCLUDE_DISABLED | INCLUDE_BOOTTIME,
    // deduplicating by filterId so every filter in our sublayer is inspected exactly once.
    fn visit(&self, mut visitor: impl FnMut(&FWPM_FILTER0)) -> Result<(), String> {
        let mut seen = std::collections::BTreeSet::<u64>::new();
        let mut scan = |template: *const FWPM_FILTER_ENUM_TEMPLATE0| -> Result<(), String> {
            unsafe {
                let mut handle = null_mut();
                check(FwpmFilterCreateEnumHandle0(self.0, template, &mut handle))?;
                let enumeration = Enumeration(self.0, handle);
                loop {
                    let mut page = Memory(null_mut());
                    let mut count = 0;
                    check(FwpmFilterEnum0(
                        self.0,
                        enumeration.1,
                        256,
                        &mut page.0,
                        &mut count,
                    ))?;
                    for i in 0..count as usize {
                        let filter = &**page.0.add(i);
                        if same(&filter.subLayerKey, &SUBLAYER) && seen.insert(filter.filterId) {
                            visitor(filter);
                        }
                    }
                    if count < 256 {
                        return Ok(());
                    }
                }
            }
        };
        scan(null())?;
        for layer_key in [
            FWPM_LAYER_ALE_AUTH_CONNECT_V4,
            FWPM_LAYER_ALE_AUTH_CONNECT_V6,
        ] {
            let template = FWPM_FILTER_ENUM_TEMPLATE0 {
                layerKey: layer_key,
                flags: FWP_FILTER_ENUM_FLAG_INCLUDE_DISABLED
                    | FWP_FILTER_ENUM_FLAG_INCLUDE_BOOTTIME,
                actionMask: u32::MAX,
                ..Default::default()
            };
            scan(&template)?;
        }
        Ok(())
    }

    fn registered(&self) -> Result<bool, String> {
        unsafe {
            let mut provider = Memory(null_mut());
            let rc = FwpmProviderGetByKey0(self.0, &PROVIDER, &mut provider.0);
            if rc == FWP_E_PROVIDER_NOT_FOUND as u32 {
                return Ok(false);
            }
            check(rc)?;
            let mut sub = Memory(null_mut());
            let rc = FwpmSubLayerGetByKey0(self.0, &SUBLAYER, &mut sub.0);
            if rc == FWP_E_SUBLAYER_NOT_FOUND as u32 {
                return Ok(false);
            }
            check(rc)?;
            Ok((*provider.0).flags == FWPM_PROVIDER_FLAG_PERSISTENT
                && (*sub.0).weight == 0xff00
                && (*sub.0).flags == FWPM_SUBLAYER_FLAG_PERSISTENT
                && (*sub.0)
                    .providerKey
                    .as_ref()
                    .is_some_and(|k| same(k, &PROVIDER)))
        }
    }

    pub fn inspect(&self, spec: Option<&WfpRuleSpec>) -> Result<Proof, String> {
        let registered = self.registered()?;
        let mut expected = BTreeMap::<Filter, usize>::new();
        let mut apps = BTreeMap::new();
        let plan = spec.map(build_rule_plan).unwrap_or_default();
        for rule in &plan {
            *expected
                .entry(Filter::planned(rule, &mut apps)?)
                .or_default() += 1;
        }
        let mut count = 0;
        let mut matched = 0;
        self.visit(|f| {
            count += 1;
            if let Some(n) = unsafe { Filter::live(f) }.and_then(|f| expected.get_mut(&f)) {
                if *n > 0 {
                    *n -= 1;
                    matched += 1;
                }
            }
        })?;
        Ok(Proof {
            registered,
            count,
            verified: verified(registered, plan.len(), matched, count),
        })
    }

    pub fn remove(&self) -> Result<(), String> {
        let mut ids = Vec::new();
        self.visit(|f| ids.push(f.filterId))?;
        unsafe {
            for id in ids {
                check(FwpmFilterDeleteById0(self.0, id))?;
            }
            let rc = FwpmSubLayerDeleteByKey0(self.0, &SUBLAYER);
            if rc != FWP_E_SUBLAYER_NOT_FOUND as u32 {
                check(rc)?;
            }
            let rc = FwpmProviderDeleteByKey0(self.0, &PROVIDER);
            if rc != FWP_E_PROVIDER_NOT_FOUND as u32 {
                check(rc)?;
            }
        }
        Ok(())
    }

    pub fn replace(&self, spec: &WfpRuleSpec) -> Result<(), String> {
        self.remove()?;
        let mut provider_name = wide("Claude Shield Anti-Leak Provider");
        let mut sub_name = wide("Claude Shield Anti-Leak Sublayer");
        let mut provider_key = PROVIDER;
        let mut service_name = wide(crate::service::NAME);
        let provider = FWPM_PROVIDER0 {
            providerKey: PROVIDER,
            serviceName: service_name.as_mut_ptr(),
            flags: FWPM_PROVIDER_FLAG_PERSISTENT,
            displayData: FWPM_DISPLAY_DATA0 {
                name: provider_name.as_mut_ptr(),
                description: null_mut(),
            },
            ..Default::default()
        };
        let sub = FWPM_SUBLAYER0 {
            subLayerKey: SUBLAYER,
            providerKey: &mut provider_key,
            flags: FWPM_SUBLAYER_FLAG_PERSISTENT,
            weight: 0xff00,
            displayData: FWPM_DISPLAY_DATA0 {
                name: sub_name.as_mut_ptr(),
                description: null_mut(),
            },
            ..Default::default()
        };
        unsafe {
            check(FwpmProviderAdd0(self.0, &provider, null_mut()))?;
            check(FwpmSubLayerAdd0(self.0, &sub, null_mut()))?;
        }
        let mut apps = BTreeMap::new();
        for rule in build_rule_plan(spec) {
            Filter::planned(&rule, &mut apps)?.add(self.0, &rule.to_string())?;
        }
        Ok(())
    }
}
