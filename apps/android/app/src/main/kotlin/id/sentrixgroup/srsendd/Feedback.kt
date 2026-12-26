package id.sentrixgroup.srsendd

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build

/**
 * "Send feedback" in Settings: a mail the person writes and sends with their
 * own mail app, or the page on GitHub where they pick a form. The app does
 * not send the mail, the person does, and it adds only what is shown in the
 * mail before it is sent.
 */
object Feedback {
    const val ADDRESS = "hello@sentrixgroup.id"

    /** The page where the person picks the bug form or the feature form. Nothing is filled in. */
    const val GITHUB = "https://github.com/Sentrix-Group/srsendd/issues/new/choose"

    /**
     * What the mail starts with: the line to write under, room to write, then
     * the three facts that help with a problem. No file names, links or logs.
     */
    fun body(lead: String, app: String, android: String, model: String): String =
        "$lead\n\n\n\nsrsendd $app\nAndroid $android\n$model\n"

    /** The mailto address with subject and text, each encoded so that a space, a line end and "&" survive. */
    fun mailto(subject: String, body: String): String = "mailto:$ADDRESS?subject=${encode(subject)}&body=${encode(body)}"

    private fun encode(text: String): String = java.net.URLEncoder.encode(text, "UTF-8").replace("+", "%20")

    /** The brand and model of the phone, once when the model already names the brand. */
    fun model(manufacturer: String?, model: String?): String {
        val brand = manufacturer.orEmpty().trim()
        val name = model.orEmpty().trim()
        return if (brand.isEmpty() || name.startsWith(brand, ignoreCase = true)) name else "$brand $name"
    }

    /**
     * Opens the mail app with the mail ready to write. False when the phone has
     * no mail app: the caller then shows the address instead.
     */
    fun mail(context: Context, app: String, start: (Intent) -> Unit = { context.startActivity(it) }): Boolean {
        val text = body(context.getString(R.string.feedback_lead), app, Build.VERSION.RELEASE.orEmpty(), model(Build.MANUFACTURER, Build.MODEL))
        val intent = Intent(Intent.ACTION_SENDTO, Uri.parse(mailto(context.getString(R.string.feedback_subject), text)))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        return try {
            start(intent)
            true
        } catch (_: ActivityNotFoundException) {
            false
        }
    }
}
