import Foundation

// MARK: - Spaces, Purify, Events & Desktop Co-op QR Actions

@MainActor
extension ShieldMobileViewModel {
    // MARK: - Spaces & Purify (Staged Keychain Alias Rollback)

    public func refreshSpaces() async {
        if let snap = try? await bridge.listSpaces() {
            spacesSnapshot = snap
        }
    }

    public func saveSpace(
        input: MobileSpaceUpsertInput,
        username: String,
        secret: String,
        clearCredentials: Bool
    ) async -> Bool {
        let oldCredentialRef = input.credential_ref?.trimmingCharacters(in: .whitespacesAndNewlines)
        let nonEmptyOldRef = (oldCredentialRef?.isEmpty == false) ? oldCredentialRef : nil

        var targetCredentialRef: String? = nonEmptyOldRef
        var newlyStagedAlias: String?
        var shouldDeleteOldOnSuccess = false

        if input.upstream_kind == "system_tun_direct" {
            targetCredentialRef = nil
            shouldDeleteOldOnSuccess = (nonEmptyOldRef != nil)
        } else {
            let cleanUser = username.trimmingCharacters(in: .whitespacesAndNewlines)
            let cleanSecret = secret.trimmingCharacters(in: .whitespacesAndNewlines)
            if clearCredentials {
                targetCredentialRef = nil
                shouldDeleteOldOnSuccess = (nonEmptyOldRef != nil)
            } else if !cleanUser.isEmpty || !cleanSecret.isEmpty {
                let stagedAlias = "cred_\(UUID().uuidString)"
                do {
                    try keychain.save(
                        UpstreamCredential(username: cleanUser, secret: cleanSecret),
                        forAlias: stagedAlias
                    )
                    newlyStagedAlias = stagedAlias
                    targetCredentialRef = stagedAlias
                    shouldDeleteOldOnSuccess = (nonEmptyOldRef != nil && nonEmptyOldRef != stagedAlias)
                } catch {
                    showBanner(error.localizedDescription, tone: .danger)
                    return false
                }
            }
        }

        let finalInput = MobileSpaceUpsertInput(
            id: input.id,
            name: input.name,
            color: input.color,
            expected_ip: input.expected_ip,
            target_tz: input.target_tz,
            country_code: input.country_code,
            upstream_kind: input.upstream_kind,
            upstream_host: input.upstream_kind == "system_tun_direct" ? nil : input.upstream_host,
            upstream_port: input.upstream_kind == "system_tun_direct" ? nil : input.upstream_port,
            credential_ref: targetCredentialRef,
            min_purity_score: input.min_purity_score
        )

        do {
            let outcome = try await bridge.upsertSpace(finalInput)
            if outcome.ok {
                spacesSnapshot = outcome.store
                lastAuditedSpaceId = nil
                if shouldDeleteOldOnSuccess, let oldRef = nonEmptyOldRef {
                    try? keychain.delete(forAlias: oldRef)
                }
                showBanner(outcome.message, tone: .good)
                if let active = spacesSnapshot.activeSpace {
                    do {
                        gateStatus = try await bridge.rebindGate(
                            spaceId: active.id,
                            upstream: resolveUpstream(for: active)
                        )
                    } catch {
                        gateStatus = bridge.gateStatus()
                        showBanner(error.localizedDescription, tone: .warn)
                    }
                    aegisSession.invalidateMountedWebView()
                }
                syncWidgetSnapshot()
                return true
            } else {
                // Roll back the staged credential alias and reload the last committed store snapshot.
                if let staged = newlyStagedAlias {
                    try? keychain.delete(forAlias: staged)
                }
                await refreshSpaces()
                showBanner(outcome.message, tone: .warn)
                return false
            }
        } catch {
            if let staged = newlyStagedAlias {
                try? keychain.delete(forAlias: staged)
            }
            await refreshSpaces()
            showBanner(error.localizedDescription, tone: .danger)
            return false
        }
    }

    public func switchSpace(to space: MobileSpaceConfig) async {
        do {
            let outcome = try await bridge.switchSpace(spaceId: space.id)
            if outcome.ok {
                spacesSnapshot = outcome.store
                lastAuditedSpaceId = nil
                let upstream = resolveUpstream(for: space)
                if gateStatus.running {
                    gateStatus = try await bridge.rebindGate(spaceId: space.id, upstream: upstream)
                } else {
                    gateStatus = try await bridge.startGate(spaceId: space.id, upstream: upstream)
                }
                aegisSession.invalidateMountedWebView()
                showBanner("\(outcome.message)，确认出口后自动恢复", tone: .good)
                await refreshEvents()
                await runFullAudit()
            } else {
                await refreshSpaces()
                showBanner(outcome.message, tone: .warn)
            }
        } catch {
            await refreshSpaces()
            showBanner(error.localizedDescription, tone: .danger)
        }
    }

    public func purifySpace(_ space: MobileSpaceConfig) async {
        do {
            let outcome = try await aegisSession.purifySpace(space)
            spacesSnapshot = outcome.store
            showBanner("「\(space.name)」已换成全新环境", tone: .good)
            await refreshEvents()
        } catch {
            showBanner(error.localizedDescription, tone: .danger)
        }
    }

    public func deleteSpace(_ space: MobileSpaceConfig) async {
        do {
            let outcome = try await bridge.deleteSpace(spaceId: space.id)
            if outcome.ok {
                spacesSnapshot = outcome.store
                if let alias = space.credential_ref, !alias.isEmpty {
                    try? keychain.delete(forAlias: alias)
                }
                showBanner(outcome.message, tone: .good)
            } else {
                await refreshSpaces()
                showBanner(outcome.message, tone: .warn)
            }
        } catch {
            await refreshSpaces()
            showBanner(error.localizedDescription, tone: .danger)
        }
    }

    public func loadCredentialPreview(for space: MobileSpaceConfig) -> UpstreamCredential? {
        guard let alias = space.credential_ref else { return nil }
        return try? keychain.load(forAlias: alias)
    }

    public func exportSpaceQRURI(spaceId: String) async -> String? {
        do {
            let res = try await bridge.exportSpaceQR(spaceId: spaceId)
            return res.uri
        } catch {
            showBanner(error.localizedDescription, tone: .warn)
            return nil
        }
    }

    // MARK: - Events & Desktop Co-op QR (Shared Rust Submitter + Trusted Origin Confirmation)

    public func refreshEvents() async {
        if let list = try? await bridge.loadEvents(sinceTimestamp: 0) {
            events = list.reversed()
        }
        if let summary = try? await bridge.loadEventsSummary() {
            eventsSummary = summary
        }
        if !MobileGuardianSerialStore.shared.isSerialBound() && !guardianSerialSyncing {
            await refreshGuardianSerial()
        }
    }

    public func refreshGuardianSerial() async {
        guard !guardianSerialSyncing else { return }
        guardianSerialSyncing = true
        defer { guardianSerialSyncing = false }
        guardianSerial = await MobileGuardianSerialStore.shared.ensureSerialFormatted()
    }

    public func equipGuardianCard(_ level: Int?) {
        let maxLevel = resolvedGuardianRank.rank.level
        if let level, level > maxLevel { return }
        MobileGuardianSerialStore.shared.saveEquippedLevel(level)
        equippedGuardianLevel = level
        if let level, let ed = MobileGuardianRank.all.first(where: { $0.level == level }) {
            showBanner("已佩戴「\(ed.title) · \(ed.editionName)」卡面。", tone: .good)
        } else {
            showBanner("已切换为自动跟随守护等级。", tone: .good)
        }
    }

    public func refreshInstalledProxyApps() {
        #if canImport(UIKit)
        installedProxyApps = LocalIOSProxyDetector.detectInstalled()
        #endif
    }

    public func importRulesToInstalledProxy(_ target: InstalledIOSProxyApp) async {
        #if canImport(UIKit)
        if selectedRuleClientId != target.ruleClientId {
            selectedRuleClientId = target.ruleClientId
            await regenerateRules()
        }
        // Shadowrocket ships a built-in `PROXY` policy; pointing the module there means it can never
        // reference a group the user's config lacks (the FlClash "proxy not found" class of bug).
        let moduleBundle: MobileRuleBundle?
        if target.id == "shadowrocket" {
            moduleBundle = try? await bridge.generateRules(
                clientId: target.ruleClientId,
                proxyGroup: "PROXY",
                blockTelemetry: ruleBlockTelemetry,
                blockIPv6: ruleBlockIPv6,
                blockQuic: ruleBlockQuic
            )
        } else {
            moduleBundle = currentRuleBundle
        }
        guard let bundle = moduleBundle else {
            showBanner("规则尚未就绪，请稍后再试。", tone: .warn)
            return
        }
        let res = await LocalIOSProxyDetector.launchDirectImport(app: target, bundle: bundle)
        showBanner(res.message, tone: res.launched ? .good : .warn)
        #endif
    }

    public func handleScannedQRCode(_ qrText: String) async {
        do {
            let parsed = try await bridge.parseCoopQR(qrText)
            switch parsed {
            case .spaceBenchmark(let benchmark):
                let input = MobileSpaceUpsertInput(
                    id: nil,
                    name: benchmark.space_name,
                    color: "indigo",
                    expected_ip: benchmark.expected_ip,
                    target_tz: benchmark.target_tz,
                    country_code: benchmark.country_code,
                    upstream_kind: "system_tun_direct",
                    upstream_host: nil,
                    upstream_port: nil,
                    credential_ref: nil,
                    min_purity_score: benchmark.min_purity_score
                )
                let ok = await saveSpace(input: input, username: "", secret: "", clearCredentials: false)
                if ok {
                    selectedTab = .spaces
                }
            case .desktopPhoneCheck(let target):
                if target.trusted_origin {
                    await submitNativeReportToDesktop(target, allowUntrusted: false)
                } else {
                    pendingUntrustedPhoneCheck = target
                }
            }
        } catch {
            showBanner(error.localizedDescription, tone: .danger)
        }
    }

    public func clearPendingUntrustedPhoneCheck() {
        pendingUntrustedPhoneCheck = nil
    }

    public func confirmUntrustedPhoneCheck(_ confirmed: DesktopPhoneCheckQrModel) async {
        if pendingUntrustedPhoneCheck?.id == confirmed.id {
            pendingUntrustedPhoneCheck = nil
        }
        await submitNativeReportToDesktop(confirmed, allowUntrusted: true)
    }

    public func cancelPendingUntrustedPhoneCheck() {
        pendingUntrustedPhoneCheck = nil
        showBanner("已取消发送", tone: .warn)
    }

    /// Dedicated non-coalesced full audit for desktop QR phone-check submission.
    /// Never short-circuits on `isAuditing` and never falls back to a stale `self.auditReport`.
    private func fetchFreshAuditForQr(space: MobileSpaceConfig?) async -> MobileAuditReport? {
        let expectedIP = space?.expected_ip.isEmpty == false ? space?.expected_ip : nil
        let upstream = resolveUpstream(for: space)
        do {
            let report = try await bridge.runAudit(
                expectedIP: expectedIP,
                deviceTimezone: TimeZone.current.identifier,
                upstream: upstream
            )
            auditReport = report
            lastAuditedSpaceId = space?.id ?? "primary"
            syncWidgetSnapshot()
            return report
        } catch {
            showBanner("检测没有完成：\(error.localizedDescription)", tone: .danger)
            return nil
        }
    }

    private func submitNativeReportToDesktop(
        _ target: DesktopPhoneCheckQrModel,
        allowUntrusted: Bool
    ) async {
        phoneCheckLive = MobilePhoneCheckLiveState(
            recipientHost: target.recipient_host,
            stage: .probing,
            message: "大约需要 10 秒"
        )
        guard let report = await fetchFreshAuditForQr(space: activeSpace) else {
            phoneCheckLive = MobilePhoneCheckLiveState(
                recipientHost: target.recipient_host,
                stage: .failed,
                message: "检测没有完成，请确认网络和代理正常后重试"
            )
            return
        }
        phoneCheckLive = MobilePhoneCheckLiveState(
            recipientHost: target.recipient_host,
            stage: .submitting,
            report: report,
            message: "纯净度 \(report.grade) 级 · \(report.purity_score) 分"
        )
        do {
            let reportData = try JSONEncoder().encode(report)
            guard let reportJson = String(data: reportData, encoding: .utf8) else {
                phoneCheckLive = MobilePhoneCheckLiveState(
                    recipientHost: target.recipient_host,
                    stage: .failed,
                    report: report,
                    message: "结果没能发出，请重试"
                )
                return
            }
            let languagesCsv = Locale.preferredLanguages.prefix(5).joined(separator: ",")
            let outcome = try await bridge.coopSubmitPhoneCheck(
                qrUrl: target.submit_url,
                reportJson: reportJson,
                languagesCsv: languagesCsv,
                allowUntrusted: allowUntrusted
            )
            phoneCheckLive = MobilePhoneCheckLiveState(
                recipientHost: target.recipient_host,
                stage: outcome.ok ? .done : .failed,
                report: report,
                message: outcome.message.isEmpty ? "电脑上已经能看到结果了" : outcome.message
            )
            await refreshEvents()
        } catch {
            phoneCheckLive = MobilePhoneCheckLiveState(
                recipientHost: target.recipient_host,
                stage: .failed,
                report: report,
                message: error.localizedDescription
            )
        }
    }
}
