package id.sentrixgroup.srsendd

/** The GitHub build: the only one that looks for a newer version of itself. */
object Dist {
    val updates: SelfUpdate? = Updater
    val apps: AppLister? = InstalledApps
}
