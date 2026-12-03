package com.claudeshield.mobile

import com.claudeshield.mobile.aegis.AegisNetworkTransitionGuard
import com.claudeshield.mobile.aegis.AegisRoute
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class AegisNetworkWatcherTest {
    private val initial = AegisRoute(vpnActive = true, activeHandle = 2L, transportMask = 18)
    private val guard = AegisNetworkTransitionGuard(setOf(1L, 2L), initial)

    @Test fun stickyCallbacksAndSignalUpdatesLeaveGateAlone() {
        assertNull(guard.onAvailable(1L, initial))
        assertNull(guard.onAvailable(2L, initial))
        assertNull(guard.onCapabilitiesChanged(2L, initial))
        assertNull(guard.onAvailable(3L, initial))
        assertNull(guard.onLost(3L, false, initial))
    }

    @Test fun vpnDropTripsEvenOnTheSameHandle() {
        val dropped = initial.copy(vpnActive = false)
        assertEquals(true, guard.onCapabilitiesChanged(2L, dropped)?.vpnDropped)
        assertNull(guard.onCapabilitiesChanged(2L, dropped))
        assertNotNull(guard.onLost(1L, false, dropped))
    }

    @Test fun activeNetworkOrUnderlyingTransportSwitchTrips() {
        val cellular = initial.copy(transportMask = 17)
        assertNotNull(guard.onCapabilitiesChanged(2L, cellular))
        assertNull(guard.onCapabilitiesChanged(2L, cellular))
        assertNotNull(guard.onAvailable(3L, cellular.copy(activeHandle = 3L)))
    }

    @Test fun losingActiveOrVpnNetworkTripsBeforeSnapshotCatchesUp() {
        assertNotNull(guard.onLost(2L, false, initial))
        assertNotNull(guard.onLost(1L, true, initial))
        assertNotNull(guard.onAvailable(1L, initial.copy(activeHandle = 1L)))
    }
}
