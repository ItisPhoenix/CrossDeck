import groovy.json.JsonSlurper

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

val brand = JsonSlurper().parse(rootProject.file("../../brand.json")) as Map<*, *>
android {
    namespace = "io.github.itisphoenix.crossdeck3"
    compileSdk = 37
    defaultConfig {
        applicationId = brand["androidId"] as String
        minSdk = 31
        targetSdk = 37
        versionCode = 1
        versionName = "3.0.0-m0"
        manifestPlaceholders["appName"] = brand["name"] as String
    }
    buildFeatures { compose = true }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
    lint { abortOnError = true }
}

dependencyLocking { lockAllConfigurations() }
dependencies {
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
tasks.named("preBuild") { dependsOn("syncSharedAssets") }
