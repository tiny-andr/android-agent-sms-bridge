package com.tinyandr.smsbridge.client

import android.content.Context
import com.tinyandr.smsbridge.client.repository.AppRepositoryImpl

/**
 * Process-wide wiring. [init] is called once from [ClientApp]; the concrete
 * implementation is installed there so activities can keep talking to the
 * [AppRepository] interface (and tests can install a fake).
 */
object AppContainer {
    @Volatile
    private var repository: AppRepository? = null

    fun init(context: Context) {
        val app = context.applicationContext
        if (repository == null) {
            synchronized(this) {
                if (repository == null) {
                    repository = create(app)
                }
            }
        }
    }

    fun repository(context: Context): AppRepository =
        repository ?: throw IllegalStateException("AppContainer.init() was not called")

    /** Replaces the instance (tests only). */
    fun install(appRepository: AppRepository) {
        repository = appRepository
    }

    private fun create(context: Context): AppRepository = impl(context)
}

/**
 * Filled in by the wiring stage: constructs `AppRepositoryImpl` and starts the
 * background scheduler. Kept as a separate top-level function so the scaffold
 * compiles before the repository layer exists.
 */
private fun impl(context: Context): AppRepository = AppRepositoryImpl(context)
