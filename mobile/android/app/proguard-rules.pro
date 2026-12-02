# Keep JNI bridge class and every native method symbol intact for Rust JNI lookup.
-keep class com.claudeshield.mobile.core.NativeCoreBridge {
    *;
}

# Keep kotlinx.serialization serializers & DTO classes.
-keepattributes *Annotation*, InnerClasses
-dontnote kotlinx.serialization.AnnotationsKt
-keepclassmembers class kotlinx.serialization.json.** {
    *** Companion;
}
-keepclasseswithmembers class kotlinx.serialization.json.** {
    kotlinx.serialization.KSerializer serializer(...);
}
-keep,includedescriptorclasses class com.claudeshield.mobile.core.**$$serializer { *; }
-keepclassmembers class com.claudeshield.mobile.core.** {
    *** Companion;
}
-keepclasseswithmembers class com.claudeshield.mobile.core.** {
    kotlinx.serialization.KSerializer serializer(...);
}

# Keep AndroidX Security Crypto / Tink primitives.
-keep class androidx.security.crypto.** { *; }
-keep class com.google.crypto.tink.** { *; }

# Keep ZXing embedded scanner activity.
-keep class com.journeyapps.barcodescanner.** { *; }
