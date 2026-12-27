package io.github.spoerkfabian.knowlify

import android.text.format.DateUtils
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import io.github.spoerkfabian.knowlify.core.Contact
import io.github.spoerkfabian.knowlify.core.DeviceInfo
import io.github.spoerkfabian.knowlify.core.DevicesState
import io.github.spoerkfabian.knowlify.core.Pairing

/** How many digits a code has. */
private const val DIGITS = 6

/** The user's other devices: which there are, and how to connect another one. */
@Composable
fun DevicesScreen(sync: DeviceSync, onBack: () -> Unit, modifier: Modifier) {
    BackHandler(onBack = onBack)
    DisposableEffect(Unit) { onDispose(sync::endPairing) }
    Column(
        modifier.verticalScroll(rememberScrollState()).padding(horizontal = 20.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(Modifier.fillMaxWidth().padding(top = 20.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onBack) { Icon(painterResource(R.drawable.ic_back), stringResource(R.string.back)) }
            Text(stringResource(R.string.devices), Modifier.weight(1f), style = MaterialTheme.typography.headlineMedium)
            Switch(sync.isOn, sync::turn)
        }
        Column(Modifier.widthIn(max = 620.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(stringResource(R.string.devices_text), color = MaterialTheme.colorScheme.onSurfaceVariant)
            sync.problem?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            val state = sync.state
            when {
                !sync.isOn -> Text(stringResource(R.string.devices_off))
                state != null -> Connected(sync, state)
                sync.problem == null -> Text(stringResource(R.string.please_wait))
            }
        }
    }
}

@Composable
private fun Connected(sync: DeviceSync, state: DevicesState) {
    for (device in state.devices) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(device.name, style = MaterialTheme.typography.titleMedium)
                Text(contact(device), color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            TextButton({ sync.forget(device.id) }) { Text(stringResource(R.string.forget)) }
        }
    }
    for (problem in state.problems) Text(problem, color = MaterialTheme.colorScheme.error)
    if (state.devices.isNotEmpty()) HorizontalDivider()
    when (val pairing = state.pairing) {
        Pairing.Idle -> Connect(sync)
        is Pairing.Showing -> {
            Text(stringResource(R.string.type_this_code))
            Text(pairing.code.chunked(DIGITS / 2).joinToString(" "), style = MaterialTheme.typography.displayMedium)
            Text(
                stringResource(R.string.type_this_address, state.addresses.joinToString(" / ")),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            TextButton(sync::endPairing) { Text(stringResource(R.string.cancel)) }
        }
        Pairing.Searching -> {
            CircularProgressIndicator()
            Text(stringResource(R.string.searching_device))
            TextButton(sync::endPairing) { Text(stringResource(R.string.cancel)) }
        }
        is Pairing.Done -> {
            Text(stringResource(R.string.connected_with, pairing.name))
            Button(sync::endPairing) { Text(stringResource(R.string.ok)) }
        }
        is Pairing.Failed -> {
            Text(pairing.reason, color = MaterialTheme.colorScheme.error)
            Button(sync::endPairing) { Text(stringResource(R.string.try_again)) }
        }
    }
}

@Composable
private fun Connect(sync: DeviceSync) {
    var code by remember { mutableStateOf("") }
    var address by remember { mutableStateOf("") }
    Text(stringResource(R.string.connect_text))
    Button(sync::showCode) { Text(stringResource(R.string.show_code)) }
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
        OutlinedTextField(
            code,
            { typed -> code = typed.filter(Char::isDigit).take(DIGITS) },
            Modifier.weight(1f),
            label = { Text(stringResource(R.string.enter_code)) },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
            singleLine = true,
        )
        Button({ sync.enterCode(code, address) }, enabled = code.length == DIGITS) { Text(stringResource(R.string.connect)) }
    }
    OutlinedTextField(
        address,
        { address = it },
        Modifier.fillMaxWidth(),
        label = { Text(stringResource(R.string.enter_address)) },
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
        singleLine = true,
    )
}

@Composable
private fun contact(device: DeviceInfo): String {
    val now = when (device.contact) {
        Contact.AWAY -> stringResource(R.string.device_away)
        Contact.PRESENT -> stringResource(R.string.device_present)
        Contact.BUSY -> stringResource(R.string.device_busy)
    }
    val last = device.last ?: return now
    val time = DateUtils.getRelativeTimeSpanString(last, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS)
    return stringResource(R.string.last_exchange, now, time)
}
