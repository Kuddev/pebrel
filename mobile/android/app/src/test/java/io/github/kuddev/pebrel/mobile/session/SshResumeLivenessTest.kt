package io.github.kuddev.pebrel.mobile.session

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import io.github.kuddev.pebrel.mobile.connection.HostProfile
import io.github.kuddev.pebrel.mobile.connection.SshConnection
import io.github.kuddev.pebrel.ssh.NativeSshException
import io.github.kuddev.pebrel.terminal.SessionTransport
import io.github.kuddev.pebrel.terminal.TerminalCallbacks
import io.github.kuddev.pebrel.terminal.TerminalSession
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.*
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.*
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger

/** Runs the production repository with a blocked discovery worker and a responsive SSH peer. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [28], application = Application::class,
    shadows = [SshResumeLivenessTest.Terminal::class, SshResumeLivenessTest.Connection::class],
    instrumentedPackages = ["io.github.kuddev.pebrel.terminal", "io.github.kuddev.pebrel.mobile.connection"])
@ConscryptMode(ConscryptMode.Mode.OFF)
class SshResumeLivenessTest {
    @Implements(value = TerminalSession::class, isInAndroidSdk = false)
    class Terminal {
        @RealObject lateinit var real: TerminalSession
        lateinit var callbacks: TerminalCallbacks
        var closed = false
        @Implementation fun __constructor__(transport: SessionTransport, callbacks: TerminalCallbacks, scrollbackLines: Int) {
            this.callbacks = callbacks
        }
        @Implementation fun start() { started += this }
        @Implementation fun finishIfRunning() { closed = true }
        @Implementation fun colors(value: IntArray) = Unit
        companion object { val started = mutableListOf<Terminal>() }
    }

    @Implements(value = SshConnection::class, isInAndroidSdk = false)
    class Connection {
        @Implementation fun query(command: String): JSONObject {
            queries.incrementAndGet()
            check(unblockQueries.await(10, TimeUnit.SECONDS))
            if (failed && command == "exit") throw NativeSshException("NETWORK")
            return JSONObject().put("status", if (command == "exit") 0 else 1).put("stdout", "")
        }
        @Implementation fun probe() {
            probes.incrementAndGet()
            if (failed) throw NativeSshException("NETWORK")
        }
        companion object {
            var unblockQueries = CountDownLatch(0)
            val queries = AtomicInteger()
            val probes = AtomicInteger()
            @Volatile var failed = false
        }
    }

    private fun fixture(blockQueries: Boolean, block: (SessionRepository, Terminal, TestCoroutineScheduler) -> Unit) {
        Terminal.started.clear()
        Connection.unblockQueries = CountDownLatch(if (blockQueries) 1 else 0)
        Connection.queries.set(0)
        Connection.probes.set(0)
        Connection.failed = false
        val scheduler = TestCoroutineScheduler()
        Dispatchers.setMain(StandardTestDispatcher(scheduler))
        val repository = SessionRepository(ApplicationProvider.getApplicationContext())
        try {
            repository.ssh(HostProfile("fixture", "Fixture", "localhost", 22, "user"), charArrayOf())
            val terminal = Terminal.started.single()
            terminal.callbacks.onTransportReady(terminal.real)
            block(repository, terminal, scheduler)
        } finally {
            repository.foregroundChanged(false)
            repository.closeAll()
            Connection.unblockQueries.countDown()
            scheduler.runCurrent()
            Dispatchers.resetMain()
        }
    }

    private fun await(scheduler: TestCoroutineScheduler, condition: () -> Boolean) {
        repeat(300) {
            scheduler.runCurrent()
            if (condition()) return
            Thread.sleep(10)
        }
        fail("IO worker did not reach the expected state")
    }

    @Test fun foregroundResumeKeepsAHealthySessionWhileDiscoveryIsBlocked() = fixture(true) { repository, terminal, clock ->
        await(clock) { Connection.queries.get() > 0 }
        repository.foregroundChanged(false)
        repository.foregroundChanged(true)
        await(clock) { Connection.probes.get() > 0 || Connection.queries.get() > 1 }
        clock.advanceTimeBy(6_000)
        clock.runCurrent()
        assertFalse("returning from the document picker must not close a healthy SSH socket", terminal.closed)
        assertSame(terminal.real, repository.sessions.value.single().terminal)
        assertEquals("ready", repository.sessions.value.single().status)
    }

    @Test fun aFailedRoundTripStillReconnectsTheSameTab() = fixture(false) { repository, terminal, clock ->
        Connection.failed = true
        val id = repository.sessions.value.single().id
        repository.foregroundChanged(true)
        await(clock) { terminal.closed }
        assertEquals(id, repository.sessions.value.single().id)
        assertTrue(repository.sessions.value.single().status in setOf("reconnecting", "connecting"))
    }

    @Test fun backgroundingCancelsTheResumeDecisionWithoutClosingTheSocket() = fixture(true) { repository, terminal, clock ->
        repository.foregroundChanged(true)
        await(clock) { Connection.probes.get() > 0 || Connection.queries.get() > 1 }
        repository.foregroundChanged(false)
        clock.advanceTimeBy(6_000)
        clock.runCurrent()
        assertFalse(terminal.closed)
        assertSame(terminal.real, repository.sessions.value.single().terminal)
    }
}
