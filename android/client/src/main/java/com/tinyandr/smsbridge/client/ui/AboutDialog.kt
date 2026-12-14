package com.tinyandr.smsbridge.client.ui

import android.app.Activity
import android.app.Dialog
import android.content.Intent
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.net.Uri
import android.view.ViewGroup
import android.view.Window
import com.tinyandr.smsbridge.client.BuildConfig
import com.tinyandr.smsbridge.client.R
import com.tinyandr.smsbridge.client.databinding.DialogAboutBinding

/** The "About" card shown from the overflow menu; also links the repository. */
object AboutDialog {

    fun show(activity: Activity) {
        val binding = DialogAboutBinding.inflate(activity.layoutInflater)
        binding.tvVersion.text = activity.getString(R.string.about_version, BuildConfig.VERSION_NAME)

        val dialog = Dialog(activity)
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE)
        dialog.setContentView(binding.root)
        dialog.window?.setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
        dialog.window?.setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)

        binding.btnClose.setOnClickListener { dialog.dismiss() }
        binding.btnRepo.setOnClickListener { openRepo(activity) }
        dialog.show()
    }

    fun openRepo(activity: Activity) {
        val url = activity.getString(R.string.about_repo_url)
        val ok = runCatching {
            activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
        }.isSuccess
        if (!ok) Render.toast(activity, activity.getString(R.string.not_available))
    }
}
