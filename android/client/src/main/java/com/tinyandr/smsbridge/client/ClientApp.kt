package com.tinyandr.smsbridge.client

import android.app.Application

class ClientApp : Application() {
    override fun onCreate() {
        super.onCreate()
        AppContainer.init(this)
    }
}
