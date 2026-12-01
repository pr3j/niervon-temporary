plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

// Cargokit: compiles the Rust `niervon_api` cdylib for each Android ABI
// and drops the resulting libniervon_api.so into the right per-buildType
// jniLibs directory, so the FRB-generated Dart loader (stem
// `niervon_api`, see lib/src/rust/frb_generated.dart) finds it.
// Applied (and configured) from cargokit_config.gradle — the cargokit
// extension is created dynamically by a Groovy plugin and is not visible
// to Kotlin DSL's static compilation.
apply(from = "cargokit_config.gradle")

android {
    namespace = "com.niervon.niervon"
    compileSdk = flutter.compileSdkVersion
    // Installed locally (26.1 is too old for AGP 9's SDK XML v4 warning;
    // 28.2 is present in C:\Users\Leonos\AppData\Local\Android\Sdk\ndk).
    ndkVersion = "28.2.13676358"

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        // TODO: Specify your own unique Application ID (https://developer.android.com/studio/build/application-id.html).
        applicationId = "com.niervon.niervon"
        // You can update the following values to match your application needs.
        // For more information, see: https://flutter.dev/to/review-gradle-config.
        minSdk = flutter.minSdkVersion
        targetSdk = flutter.targetSdkVersion
        versionCode = flutter.versionCode
        versionName = flutter.versionName
    }

    buildTypes {
        release {
            // TODO: Add your own signing config for the release build.
            // Signing with the debug keys for now, so `flutter run --release` works.
            signingConfig = signingConfigs.getByName("debug")
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

flutter {
    source = "../.."
}
