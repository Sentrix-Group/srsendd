package id.sentrixgroup.srsendd

import android.content.Context
import android.content.SharedPreferences
import android.content.res.Configuration
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.util.Locale

/** The few settings of the app. Nothing here is technical: no relay, no network options. */
object Prefs {
    private var store: SharedPreferences? = null

    /** Whether finished transfers are written to the history. On by default. */
    var keepHistory by mutableStateOf(true)
        private set

    /** Whether received files go into a folder for the day. On by default. */
    var dayFolders by mutableStateOf(true)
        private set

    /** Whether the app plays its two sounds. On by default; a silent phone stays silent. */
    var sounds by mutableStateOf(true)
        private set

    /** "" follows the system; otherwise a language tag: "id" or "en". */
    var language by mutableStateOf("")
        private set

    /** What the person called this device; "" is the maker and the model. */
    var deviceName by mutableStateOf("")
        private set

    /** The name the other side sees. */
    fun shownDeviceName(): String = deviceName.ifEmpty { DeviceName.default() }

    /** Keeps [text] as the name, cleaned; nothing left means the maker and the model again. */
    fun chooseDeviceName(text: String) {
        deviceName = DeviceName.clean(text).orEmpty()
        store?.edit()?.putString(DEVICE_NAME, deviceName)?.apply()
    }

    fun init(context: Context) {
        val sp = context.applicationContext.getSharedPreferences(FILE, Context.MODE_PRIVATE)
        store = sp
        keepHistory = sp.getBoolean(HISTORY, true)
        dayFolders = sp.getBoolean(DAY_FOLDERS, true)
        sounds = sp.getBoolean(SOUNDS, true)
        language = sp.getString(LANGUAGE, "").orEmpty()
        deviceName = DeviceName.clean(sp.getString(DEVICE_NAME, "").orEmpty()).orEmpty()
    }

    fun chooseHistory(value: Boolean) {
        keepHistory = value
        store?.edit()?.putBoolean(HISTORY, value)?.apply()
    }

    fun chooseDayFolders(value: Boolean) {
        dayFolders = value
        store?.edit()?.putBoolean(DAY_FOLDERS, value)?.apply()
    }

    fun chooseSounds(value: Boolean) {
        sounds = value
        store?.edit()?.putBoolean(SOUNDS, value)?.apply()
    }

    fun chooseLanguage(tag: String) {
        language = tag
        store?.edit()?.putString(LANGUAGE, tag)?.apply()
    }

    /** The chosen language read straight from disk, for before the app has started. */
    fun languageOf(context: Context): String =
        context.applicationContext?.getSharedPreferences(FILE, Context.MODE_PRIVATE)?.getString(LANGUAGE, "").orEmpty()

    /** The locale the system gave the process, to go back to when the setting follows the system. */
    internal val systemLocale: Locale = Locale.getDefault()

    private const val FILE = "settings"
    private const val HISTORY = "history"
    private const val DAY_FOLDERS = "day_folders"
    private const val SOUNDS = "sounds"
    private const val LANGUAGE = "language"
    private const val DEVICE_NAME = "device_name"
}

/** [context] in the language the person chose in Settings, or unchanged when it follows the system. */
fun localized(context: Context): Context {
    val tag = Prefs.languageOf(context)
    if (tag.isEmpty()) {
        Locale.setDefault(Prefs.systemLocale)
        return context
    }
    val locale = Locale.forLanguageTag(tag)
    // Sizes, dates and numbers follow the chosen language too, not only the texts.
    Locale.setDefault(locale)
    val config = Configuration(context.resources.configuration)
    config.setLocale(locale)
    return context.createConfigurationContext(config)
}
