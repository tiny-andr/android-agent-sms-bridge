package com.tinyandr.smsbridge.client.sync

import android.content.Context
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.tinyandr.smsbridge.client.AppContainer
import kotlinx.coroutines.CancellationException
import java.util.concurrent.TimeUnit

/**
 * Background sync through WorkManager (the Android replacement for the Windows
 * client's timer loop).
 *
 * A single unique periodic job named [UNIQUE_WORK_NAME] is kept; interval `0`
 * cancels it, anything below Android's hard floor is raised to 15 minutes. The
 * worker asks the repository to sync every paired phone (`AppRepository.syncAll`,
 * which is also where new messages become a notification), so this class stays a
 * scheduling detail.
 */
class SyncScheduler(private val context: Context) {

    fun apply(intervalMin: Int) {
        val workManager = WorkManager.getInstance(context)
        if (intervalMin <= 0) {
            workManager.cancelUniqueWork(UNIQUE_WORK_NAME)
            return
        }
        val minutes = intervalMin.coerceAtLeast(MIN_INTERVAL_MIN).toLong()
        val request = PeriodicWorkRequestBuilder<SyncWorker>(minutes, TimeUnit.MINUTES)
            .setConstraints(
                Constraints.Builder()
                    .setRequiredNetworkType(NetworkType.CONNECTED)
                    .build(),
            )
            .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 10, TimeUnit.MINUTES)
            .build()
        workManager.enqueueUniquePeriodicWork(
            UNIQUE_WORK_NAME,
            ExistingPeriodicWorkPolicy.UPDATE,
            request,
        )
    }

    companion object {
        const val UNIQUE_WORK_NAME = "smsbridge-sync"
        /** WorkManager refuses periodic work shorter than 15 minutes. */
        const val MIN_INTERVAL_MIN = 15
    }
}

/**
 * Runs one background pass. The repository (installed by [AppContainer] from
 * `ClientApp`) owns the store, the network client and the notifier, so the
 * worker only has to ask it for [AppRepository.syncAll].
 */
class SyncWorker(
    context: Context,
    params: WorkerParameters,
) : CoroutineWorker(context, params) {

    override suspend fun doWork(): Result = try {
        val repository = AppContainer.repository(applicationContext)
        repository.syncAll()
        Result.success()
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
        // Not initialised (test harness) or a phone is unreachable: WorkManager
        // backs off and the next run tries again, exactly like the retry policy.
        Result.retry()
    }
}
