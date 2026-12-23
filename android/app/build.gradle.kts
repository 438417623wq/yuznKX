import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

val keystorePropsFile = rootProject.file("keystore.properties")
val keystoreProps = Properties().apply {
    if (keystorePropsFile.exists()) keystorePropsFile.inputStream().use { load(it) }
}
val releaseStoreFile = keystoreProps.getProperty("storeFile")?.let { rootProject.file(it) }

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

android {
    namespace = "com.kxtavern.kx"
    compileSdk = 35

    defaultConfig {
        // Keep this applicationId stable for all future version updates.
        applicationId = "com.kxtavern.kx"
        minSdk = 26
        targetSdk = 35
        versionCode = 3
        versionName = "0.1.1-stable"
        ndk {
            abiFilters += "arm64-v8a"
        }
    }

    signingConfigs {
        create("release") {
            check(releaseStoreFile?.exists() == true) {
                "The fixed release keystore is missing: ${keystoreProps.getProperty("storeFile") ?: "<unset>"}"
            }
            storeFile = releaseStoreFile
            storePassword = requireNotNull(keystoreProps.getProperty("storePassword")) { "storePassword is missing" }
            keyAlias = requireNotNull(keystoreProps.getProperty("keyAlias")) { "keyAlias is missing" }
            keyPassword = requireNotNull(keystoreProps.getProperty("keyPassword")) { "keyPassword is missing" }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("release")
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }

    sourceSets {
        getByName("main") {
            java.srcDirs(
                "src/main/java",
                "../core/src/main/kotlin",
                "../bridge/src/main/kotlin",
                "../chat/src/main/kotlin",
                "../webview/src/main/kotlin",
                "../ui/src/main/kotlin",
                "../benchmark/src/main/kotlin",
            )
        }
    }

    packaging {
        jniLibs {
            useLegacyPackaging = false
        }
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.12.01")
    implementation(composeBom)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-core")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.core:core-ktx:1.16.0")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.3")
    implementation("androidx.recyclerview:recyclerview:1.3.2")
    implementation("dev.chrisbanes.haze:haze:1.5.4")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
    debugImplementation("androidx.compose.ui:ui-tooling")
}
