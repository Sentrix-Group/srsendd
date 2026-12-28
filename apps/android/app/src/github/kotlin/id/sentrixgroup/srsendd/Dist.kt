package id.sentrixgroup.srsendd

/** The GitHub build: the only one that can update itself. */
object Dist {
    val updates: SelfUpdate? = Updater
    val apps: AppLister? = InstalledApps
    val installer: AppInstaller? = AppInstall
}
