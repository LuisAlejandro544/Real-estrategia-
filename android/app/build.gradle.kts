// android/app/build.gradle.kts
// Configuración de compilación del módulo Android (:app).
// Incluye obligatoriamente la tarea `buildRustCore` mediante `cargo-ndk` para compilar
// `rust_core` (Rust + mlua Lua 5.5 + OpenGL ES 3.0) hacia arquitecturas móviles de 32 y 64 bits:
//   - arm64-v8a (ARM 64-bit)
//   - armeabi-v7a (ARM 32-bit)
// Omite x86_64 (PC) y genera APKs separados por arquitectura en modo Debug/Release.

plugins {
    id("com.android.application")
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
        buildConfigField("long", "BUILD_TIME_EPOCH_MS", "${System.currentTimeMillis()}L")
        buildConfigField(
            "String",
            "DESIGN_RELEASES_API",
            "\"https://api.github.com/repos/LuisAlejandro544/Real-estrategia-/releases?per_page=20\""
        )
    }

    buildFeatures {
        buildConfig = true
    }

    splits {
        abi {
            isEnable = true
            reset()
            include("arm64-v8a", "armeabi-v7a")
            isUniversalApk = false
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

    sourceSets {
        named("main") {
            jniLibs.srcDirs("src/main/jniLibs")
        }
    }

    androidResources {
        // Evita compresión de binarios .glb, fuentes .ttf e imágenes .webp para lectura directa desde AAssetManager
        noCompress += listOf("glb", "ttf", "webp")
    }
}

val rustCoreDir = layout.projectDirectory.dir("../../rust_core").asFile
val jniLibsDir = layout.projectDirectory.dir("src/main/jniLibs").asFile

val buildRustCore by tasks.registering(Exec::class) {
    group = "rust"
    description = "Compila rust_core (Rust + Lua 5.5 + OpenGL ES 3.0) para arm64-v8a y armeabi-v7a usando cargo-ndk."
    workingDir = rustCoreDir
    commandLine(
        "cargo", "ndk",
        "-P", "26",
        "-t", "arm64-v8a",
        "-t", "armeabi-v7a",
        "-o", jniLibsDir.absolutePath,
        "build", "--release"
    )
}

tasks.named("preBuild") {
    dependsOn(buildRustCore)
}

dependencies {
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.1")
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
}
