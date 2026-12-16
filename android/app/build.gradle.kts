// android/app/build.gradle.kts
// Configuración de compilación del módulo Android (:app).
// Incluye obligatoriamente la tarea `buildRustCore` mediante `cargo-ndk` para compilar
// `rust_core` (Rust + mlua Lua 5.5 + OpenGL ES 3.0) hacia arquitecturas de 32 y 64 bits:
//   - arm64-v8a (ARM 64-bit)
//   - armeabi-v7a (ARM 32-bit)
//   - x86_64 (64-bit emulador / dispositivos x86)
// Prepara el .apk firmado listo para instalación directa o publicación en Uptodown.

import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "com.territorioaustral.game"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.territorioaustral.game"
        // minSdk 26 garantiza soporte completo de OpenGL ES 3.0 y AAsset64 en 32/64 bits
        minSdk = 26
        targetSdk = 35
        versionCode = 1
        versionName = "1.0.0"

        ndk {
            abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64")
        }
    }

    signingConfigs {
        create("release") {
            val keystoreFile = rootProject.file("keystore/release.jks")
            if (keystoreFile.exists()) {
                storeFile = keystoreFile
                storePassword = System.getenv("KEYSTORE_PASSWORD") ?: "territorio2027"
                keyAlias = System.getenv("KEY_ALIAS") ?: "territorio_key"
                keyPassword = System.getenv("KEY_PASSWORD") ?: "territorio2027"
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            isShrinkResources = false
            val keystoreFile = rootProject.file("keystore/release.jks")
            signingConfig = if (keystoreFile.exists()) {
                signingConfigs.getByName("release")
            } else {
                signingConfigs.getByName("debug")
            }
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
        debug {
            isDebuggable = true
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    sourceSets {
        getByName("main") {
            jniLibs.srcDirs("src/main/jniLibs")
        }
    }

    androidResources {
        // Evita compresión del binario .glb para lectura directa veloz desde AAssetManager
        noCompress += listOf("glb", "ttf")
    }
}

val buildRustCore by tasks.registering(Exec::class) {
    group = "rust"
    description = "Compila rust_core (Rust + Lua 5.5 + OpenGL ES 3.0) para arm64-v8a, armeabi-v7a y x86_64 usando cargo-ndk."
    workingDir = file("${rootProject.projectDir}/../rust_core")
    commandLine(
        "cargo", "ndk",
        "-t", "arm64-v8a",
        "-t", "armeabi-v7a",
        "-t", "x86_64",
        "-o", "${projectDir}/src/main/jniLibs",
        "build", "--release"
    )
}

tasks.named("preBuild") {
    dependsOn(buildRustCore)
}

dependencies {
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.appcompat:appcompat:1.7.0")
}
