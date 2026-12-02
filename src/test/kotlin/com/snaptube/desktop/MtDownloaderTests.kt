package com.snaptube.desktop

import com.snaptube.desktop.engine.DownloadSection
import com.snaptube.desktop.engine.DownloadSections
import com.snaptube.desktop.engine.HealthScore
import com.snaptube.desktop.engine.MtScheduler
import com.snaptube.desktop.engine.PlanAction
import com.snaptube.desktop.engine.StopRequestException
import com.snaptube.desktop.engine.WorkerRange
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * Network-free tests for the mtdownload port (EXTRACTOR-RE §4.1):
 * sections set, pure scheduler, health score, HTTP error mapping.
 */
class MtDownloaderTests {

    // ------------------------------------------------------------ sections

    @Test
    fun sectionsInsertMergesOverlapping() {
        val sections = DownloadSections()
        sections.insert(DownloadSection(0, 100))
        sections.insert(DownloadSection(50, 100))
        assertEquals(listOf(DownloadSection(0, 150)), sections.sections())
        assertEquals(150L, sections.totalDownloaded())
    }

    @Test
    fun sectionsInsertMergesTouchingNeighbours() {
        val sections = DownloadSections()
        sections.insert(DownloadSection(0, 100))
        sections.insert(DownloadSection(100, 50))
        assertEquals(listOf(DownloadSection(0, 150)), sections.sections())
    }

    @Test
    fun sectionsInsertKeepsSortedOrderAndBridgesGaps() {
        val sections = DownloadSections()
        sections.insert(DownloadSection(200, 50))
        sections.insert(DownloadSection(0, 100))
        assertEquals(
            listOf(DownloadSection(0, 100), DownloadSection(200, 50)),
            sections.sections()
        )
        assertEquals(250L, sections.lastSectionEnd())
        // Insert a section bridging the two: everything coalesces.
        sections.insert(DownloadSection(100, 100))
        assertEquals(listOf(DownloadSection(0, 250)), sections.sections())
    }

    @Test
    fun sectionsSubtractSplitsInterior() {
        val sections = DownloadSections()
        sections.insert(DownloadSection(0, 100))
        sections.subtract(DownloadSection(25, 50))
        assertEquals(
            listOf(DownloadSection(0, 25), DownloadSection(75, 25)),
            sections.sections()
        )
        assertEquals(50L, sections.totalDownloaded())
    }

    @Test
    fun sectionsSubtractTrimsEdgesAndRemovesWhole() {
        val sections = DownloadSections()
        sections.insert(DownloadSection(0, 100))
        sections.subtract(DownloadSection(50, 100))
        assertEquals(listOf(DownloadSection(0, 50)), sections.sections())
        sections.subtract(DownloadSection(0, 50))
        assertEquals(emptyList(), sections.sections())
        assertEquals(0L, sections.lastSectionEnd())
    }

    @Test
    fun sectionsJsonRoundTrip() {
        val sections = DownloadSections()
        sections.insert(DownloadSection(0, 100))
        sections.insert(DownloadSection(200, 50))
        assertEquals(
            """[{"start":0,"length":100},{"start":200,"length":50}]""",
            sections.toJson()
        )
        val restored = DownloadSections.fromJson(sections.toJson())
        assertEquals(sections.sections(), restored.sections())
    }

    @Test
    fun sectionsFromJsonToleratesBadInput() {
        assertEquals(emptyList(), DownloadSections.fromJson("").sections())
        assertEquals(emptyList(), DownloadSections.fromJson("not json").sections())
        assertEquals(emptyList(), DownloadSections.fromJson("""{"start":1}""").sections())
        assertEquals(emptyList(), DownloadSections.fromJson("""[{"start":"x","length":5}]""").sections())
    }

    @Test
    fun sectionsIsCompleteRequiresSingleCoalescedCover() {
        val sections = DownloadSections()
        assertFalse(sections.isComplete(100))
        sections.insert(DownloadSection(0, 60))
        assertFalse(sections.isComplete(100))
        sections.insert(DownloadSection(60, 40))
        assertTrue(sections.isComplete(100))
        assertFalse(sections.isComplete(101))
        assertFalse(sections.isComplete(0))
        // Two disjoint sections summing past the total are NOT complete.
        val split = DownloadSections()
        split.insert(DownloadSection(0, 60))
        split.insert(DownloadSection(70, 60))
        assertFalse(split.isComplete(100))
    }

    // ------------------------------------------------------------ scheduler

    @Test
    fun schedulerRemainingGapsSubtractsSectionsAndWorkers() {
        val sections = DownloadSections()
        sections.insert(DownloadSection(100, 100))
        sections.insert(DownloadSection(400, 100))
        val gaps = MtScheduler.remainingGaps(
            total = 1000,
            sections = sections,
            workers = listOf(WorkerRange(200, 100))
        )
        assertEquals(
            listOf(DownloadSection(0, 100), DownloadSection(300, 100), DownloadSection(500, 500)),
            gaps
        )
    }

    @Test
    fun schedulerFillsFreeSlotsWithSmallestGapsFirst() {
        val sections = DownloadSections()
        sections.insert(DownloadSection(100, 100))
        sections.insert(DownloadSection(400, 100))
        // Gaps: [0,100) len 100, [200,400) len 200, [500,1000) len 500.
        val plan = MtScheduler.plan(
            total = 1000,
            sections = sections,
            workers = emptyList(),
            softLimit = 2
        )
        assertEquals(
            listOf(PlanAction.StartWorker(0, 100), PlanAction.StartWorker(200, 200)),
            plan
        )
    }

    @Test
    fun schedulerSplitsLargestWorkerWithDivisorRule() {
        // One worker owns the whole file; two free slots.
        // chunk = max(1_000_000 / (2 + 1) + 1, 32768) = 333_334.
        val plan = MtScheduler.plan(
            total = 1_000_000,
            sections = DownloadSections(),
            workers = listOf(WorkerRange(0, 1_000_000)),
            softLimit = 3
        )
        assertEquals(
            listOf(
                PlanAction.ResizeWorker(0, 333_334),
                PlanAction.StartWorker(333_334, 333_334),
                PlanAction.StartWorker(666_668, 333_332)
            ),
            plan
        )
    }

    @Test
    fun schedulerSplitChunkHas32768Floor() {
        // chunk = max(100_000 / (3 + 1) + 1, 32768) = max(25_001, 32768) = 32_768.
        val plan = MtScheduler.plan(
            total = 100_000,
            sections = DownloadSections(),
            workers = listOf(WorkerRange(0, 100_000)),
            softLimit = 4
        )
        assertEquals(
            listOf(
                PlanAction.ResizeWorker(0, 32_768),
                PlanAction.StartWorker(32_768, 32_768),
                PlanAction.StartWorker(65_536, 32_768),
                PlanAction.StartWorker(98_304, 1_696)
            ),
            plan
        )
    }

    @Test
    fun schedulerNoFreeSlotsNoPlan() {
        val plan = MtScheduler.plan(
            total = 1000,
            sections = DownloadSections(),
            workers = listOf(WorkerRange(0, 500), WorkerRange(500, 500)),
            softLimit = 2
        )
        assertEquals(emptyList(), plan)
    }

    @Test
    fun schedulerStreamingCapRefusesWorkersLongerThanCap() {
        // A worker longer than the streaming cap is not split further.
        val plan = MtScheduler.plan(
            total = 1_000_000,
            sections = DownloadSections(),
            workers = listOf(WorkerRange(0, 1_000_000)),
            softLimit = 3,
            streamingCap = 100_000
        )
        assertEquals(emptyList(), plan)
    }

    @Test
    fun schedulerStreamingCapAllowsSplitAtOrUnderCap() {
        // Worker exactly at the cap may split; chunk = max(40_000 / 2 + 1, 32768) = 32_768.
        val plan = MtScheduler.plan(
            total = 40_000,
            sections = DownloadSections(),
            workers = listOf(WorkerRange(0, 40_000)),
            softLimit = 2,
            streamingCap = 40_000
        )
        assertEquals(
            listOf(
                PlanAction.ResizeWorker(0, 32_768),
                PlanAction.StartWorker(32_768, 7_232)
            ),
            plan
        )
    }

    // ---------------------------------------------------------- health score

    @Test
    fun healthScoreErrorPenalties() {
        val health = HealthScore()
        health.onError(498)
        assertEquals(-5, health.score)
        health.onError(495)
        assertEquals(-6, health.score)
        health.onError(404)
        assertEquals(-16, health.score)
        health.onError(0)
        assertEquals(-26, health.score)
    }

    @Test
    fun healthScoreCompletionBonus() {
        val health = HealthScore()
        health.onWorkerComplete()
        assertEquals(10, health.score)
    }

    @Test
    fun healthScoreProgressWindow() {
        val health = HealthScore(8)
        // Window not yet elapsed: no bonus.
        assertFalse(health.onProgressWindow(9_999, hadProgress = true))
        assertEquals(8, health.score)
        // Full window with progress: +2, and score >= 10 advises reschedule.
        assertTrue(health.onProgressWindow(10_000, hadProgress = true))
        assertEquals(10, health.score)
        // Full window without progress: no bonus.
        val idle = HealthScore()
        assertFalse(idle.onProgressWindow(10_000, hadProgress = false))
        assertEquals(0, idle.score)
    }

    @Test
    fun healthScoreSoftLimitAdaptationAndClamping() {
        assertEquals(4, HealthScore(0).softLimit(4))
        assertEquals(3, HealthScore(-10).softLimit(4))
        // -25 holds two full -10s (truncating division): 4 - 2 = 2.
        assertEquals(2, HealthScore(-25).softLimit(4))
        assertEquals(4, HealthScore(9).softLimit(4))
        // +10 would raise it to 5, clamped to the hard limit.
        assertEquals(4, HealthScore(10).softLimit(4))
        // Deep negative clamps at 0.
        assertEquals(0, HealthScore(-100).softLimit(4))
        assertEquals(0, HealthScore(0).softLimit(0))
    }

    // ------------------------------------------------------- error mapping

    @Test
    fun stopRequestExceptionFromHttpCodeMapping() {
        assertEquals(404, StopRequestException.fromHttpCode(404).finalStatus)
        assertEquals(500, StopRequestException.fromHttpCode(500).finalStatus)
        assertEquals(400, StopRequestException.fromHttpCode(400).finalStatus)
        assertEquals(599, StopRequestException.fromHttpCode(599).finalStatus)
        assertEquals(493, StopRequestException.fromHttpCode(302).finalStatus)
        assertEquals(493, StopRequestException.fromHttpCode(301).finalStatus)
        assertEquals(494, StopRequestException.fromHttpCode(200).finalStatus)
        assertEquals(494, StopRequestException.fromHttpCode(100).finalStatus)
    }
}
