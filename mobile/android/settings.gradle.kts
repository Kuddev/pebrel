pluginManagement {
    repositories {
        google()
        // Use Google's Maven Central mirror when the primary endpoint is rate-limited.
        maven("https://maven-central.storage-download.googleapis.com/maven2")
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        // Use Google's Maven Central mirror when the primary endpoint is rate-limited.
        maven("https://maven-central.storage-download.googleapis.com/maven2")
        mavenCentral()
    }
}
rootProject.name = "PebrelAndroid"
include(":app", ":ghostty", ":ssh", ":voice")
