plugins {
    alias(libs.plugins.android.application)
}

android {
    namespace = "com.bludosdev.bbe"
    compileSdk {
        version = release(37) {
            minorApiLevel = 2
        }
    }
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "com.bludosdev.bbe"
        minSdk = 30
        targetSdk = 37
        versionCode = 1
        versionName = "0.1.0"
        ndk {
            val bbeAbi = (project.findProperty("bbeAbi") as String?)?.trim().orEmpty()
            if (bbeAbi.isNotEmpty()) {
                abiFilters.clear()
                abiFilters += bbeAbi
            } else {
                abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64")
            }
        }
    }

    flavorDimensions += "role"
    productFlavors {
        create("editor") {
            dimension = "role"
            applicationId = "com.bludosdev.bbe"
            isDefault = true
        }
        create("player") {
            dimension = "role"
            applicationId = "com.bludosdev.bbe.runtime"
        }
    }

    signingConfigs {
        create("release") {
            val ksPath = System.getenv("BBE_KEYSTORE_PATH")
            if (!ksPath.isNullOrBlank()) {
                storeFile = file(ksPath)
                storePassword = System.getenv("BBE_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("BBE_KEY_ALIAS")
                keyPassword = System.getenv("BBE_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
            if (!System.getenv("BBE_KEYSTORE_PATH").isNullOrBlank()) {
                signingConfig = signingConfigs.getByName("release")
            }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    packaging {
        jniLibs {
            useLegacyPackaging = false
        }
    }

    androidResources {
        noCompress += "bbpak"
    }
}
