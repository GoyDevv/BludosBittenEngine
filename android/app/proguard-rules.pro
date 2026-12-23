-keepattributes SourceFile,LineNumberTable
-keep class com.bludosdev.bbe.BbeNativeBridge {
    *;
}
-keep class com.bludosdev.bbe.BbeAudioPlayer {
    *;
}
-keep class com.bludosdev.bbe.CrashHandler {
    *;
}
-keepclasseswithmembernames class * {
    native <methods>;
}
