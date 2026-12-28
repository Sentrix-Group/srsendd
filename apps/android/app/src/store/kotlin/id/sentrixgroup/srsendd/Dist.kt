package id.sentrixgroup.srsendd

/** The store build: no updater code, no permission to install packages. */
object Dist {
    val updates: SelfUpdate? = null

    /** No list of installed apps in a build for an app store. */
    val apps: AppLister? = null

    /** And nothing that installs one. */
    val installer: AppInstaller? = null
}
