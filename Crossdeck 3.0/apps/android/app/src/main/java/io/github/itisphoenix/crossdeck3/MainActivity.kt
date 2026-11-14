package io.github.itisphoenix.crossdeck3

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.json.JSONObject

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val brand = JSONObject(assets.open("brand.json").bufferedReader().use { it.readText() })
        val tokens = JSONObject(assets.open("tokens.json").bufferedReader().use { it.readText() })
        setContent {
            val systemDark = isSystemInDarkTheme()
            var dark by remember { mutableStateOf(systemDark) }
            var solid by remember { mutableStateOf(false) }
            val palette = tokens.getJSONObject(if (dark) "dark" else "light")
            fun color(key: String) = Color(android.graphics.Color.parseColor(palette.getString(key)))
            val accent = Color(android.graphics.Color.parseColor(brand.getString("accent")))
            MaterialTheme(colorScheme = if (dark) darkColorScheme(primary = accent, background = color("background"), surface = color("surface"), onSurface = color("text")) else lightColorScheme(primary = accent, background = color("background"), surface = color("surface"), onSurface = color("text"))) {
                Surface(Modifier.fillMaxSize(), color = color("background")) {
                    Box(Modifier.fillMaxSize()) {
                        // Blur only a decorative layer; content and labels stay sharp.
                        if (!solid) Box(Modifier.padding(top = 60.dp).fillMaxWidth().height(220.dp).blur(48.dp).background(Brush.horizontalGradient(listOf(accent.copy(alpha = .3f), Color(0xFF93DACD).copy(alpha = .25f)))))
                        Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().padding(24.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                            Text(brand.getString("name"), style = MaterialTheme.typography.labelLarge)
                            Text("One space.\nBoth devices.", style = MaterialTheme.typography.displaySmall)
                            SuggestionChip(onClick = {}, label = { Text("Not paired · M0 visual spike") })
                            Text("Preview only. Features arrive in later milestones.", color = color("muted"))
                            listOf("Clipboard" to "Text, images and history", "Files" to "Send and resume", "Screen" to "Mirror and control").forEach { (title, description) ->
                                Surface(shape = RoundedCornerShape(tokens.getJSONObject("radius").getInt("card").dp), color = color("surface")) {
                                    Column(Modifier.fillMaxWidth().padding(20.dp)) {
                                        Text(title, style = MaterialTheme.typography.titleMedium)
                                        Text(description, color = color("muted"))
                                        Text("Not implemented", style = MaterialTheme.typography.labelSmall, color = color("muted"))
                                    }
                                }
                            }
                            Spacer(Modifier.weight(1f))
                            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                                FilterChip(selected = dark, onClick = { dark = !dark }, label = { Text("Dark theme") })
                                FilterChip(selected = solid, onClick = { solid = !solid }, label = { Text("Solid surfaces") })
                            }
                            Text("Local first · No accounts · No telemetry", style = MaterialTheme.typography.labelSmall)
                        }
                    }
                }
            }
        }
    }
}
