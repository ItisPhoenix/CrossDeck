import groovy.json.JsonSlurper

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

val brand = JsonSlurper().parse(rootProject.file("../../brand.json")) as Map<*, *>
android {
    namespace = "io.github.itisphoenix.crossdeck3"
    ndkVersion = "27.1.12297006"
    compileSdk = 37
    defaultConfig {
        applicationId = brand["androidId"] as String
        minSdk = 31
        targetSdk = 37
        versionCode = 2
        versionName = "3.0.0-m1"
        manifestPlaceholders["appName"] = brand["name"] as String
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }
    buildFeatures { compose = true }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
    lint { abortOnError = true }
    sourceSets.getByName("main").kotlin.directories.add(layout.buildDirectory.dir("generated/uniffi").get().asFile.absolutePath)
}

dependencyLocking { lockAllConfigurations() }
dependencies {
    implementation("net.java.dev.jna:jna:5.19.1@aar")
    implementation(platform("androidx.compose:compose-bom:2026.09.00"))
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.foundation:foundation")
}

tasks.register<Copy>("syncSharedAssets") {
    from(rootProject.file("../../brand.json"))
    from(rootProject.file("../../design/tokens.json"))
    into(layout.projectDirectory.dir("src/main/assets"))
}
tasks.register<Copy>("syncInterFont") {
    from(rootProject.file("../../design/fonts/InterVariable.ttf"))
    into(layout.projectDirectory.dir("src/main/res/font"))
    rename { "inter_variable.ttf" }
}
tasks.named("preBuild") { dependsOn("syncSharedAssets", "syncInterFont") }
tasks.register<Exec>("buildAndroidBridge") {
    val args = listOf("powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", rootProject.file("../../scripts/android-bridge.ps1").toString()) +
        if (gradle.startParameter.taskNames.any { it.contains("release", ignoreCase = true) }) listOf("-Release") else emptyList()
    commandLine(*args.toTypedArray())
}
tasks.named("preBuild") { dependsOn("buildAndroidBridge") }
