# The code is open: names stay as they are, so a crash report reads like the source.
-dontobfuscate
-keepattributes SourceFile,LineNumberTable

# The Rust library finds these by name (crates/srsendd-android/src/lib.rs).
-keep class id.sentrixgroup.srsendd.Native {
    native <methods>;
}
-keep interface id.sentrixgroup.srsendd.Native$Listener {
    void onEvent(long, int, java.lang.String, java.lang.String, long, long);
    void onSecret(long, byte[]);
}
-keep interface id.sentrixgroup.srsendd.Native$Opener {
    int open(int);
}
-keepclassmembers class * implements id.sentrixgroup.srsendd.Native$Listener {
    void onEvent(long, int, java.lang.String, java.lang.String, long, long);
    void onSecret(long, byte[]);
}
-keepclassmembers class * implements id.sentrixgroup.srsendd.Native$Opener {
    int open(int);
}
