// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// CoreBluetooth BLE bearer (`wire-format.md` §14.3.1) using the exact GATT
// service & characteristic UUIDs as Android `BleBearer.kt` so iOS and Android
// devices interoperate directly during Proof-of-Presence ceremonies.

import CryptoKit
import Foundation

#if canImport(CoreBluetooth)
import CoreBluetooth
#endif

public enum BleBearerSpec {
    /// Fixed GATT service UUID shared with Android `BleBearer.SERVICE`.
    public static let serviceUUIDString = "7f3a1c64-9b2e-4d51-8a07-1e6f5c2b4d93"
    /// Client-to-server write characteristic (`BleBearer.INBOUND`).
    public static let inboundUUIDString = "7f3a1c65-9b2e-4d51-8a07-1e6f5c2b4d93"
    /// Server-to-client notify characteristic (`BleBearer.OUTBOUND`).
    public static let outboundUUIDString = "7f3a1c66-9b2e-4d51-8a07-1e6f5c2b4d93"

    /// Derive the per-ceremony advertisement UUID: first 16 bytes of
    /// `SHA-256("rhtn/1:ble" || ceremony)` — identical to Android `BleBearer.uuidFor`.
    public static func uuidFor(ceremony: Data) -> UUID {
        var hasher = SHA256()
        hasher.update(data: Data("rhtn/1:ble".utf8))
        hasher.update(data: ceremony)
        let digest = Array(hasher.finalize())
        let tuple: uuid_t = (
            digest[0], digest[1], digest[2], digest[3],
            digest[4], digest[5], digest[6], digest[7],
            digest[8], digest[9], digest[10], digest[11],
            digest[12], digest[13], digest[14], digest[15]
        )
        return UUID(uuid: tuple)
    }
}

#if canImport(CoreBluetooth)
/// CoreBluetooth BLE link supporting both Central (scanner) and Peripheral
/// (advertiser) roles for `Bearer.carry` / `Bearer.Reassembly`.
public final class BleBearer: NSObject, BearerLink, @unchecked Sendable {
    public let reassembly = Bearer.Reassembly()

    private let lock = NSLock()
    private let queue = DispatchQueue(label: "com.comptus.fueros.ble")
    private var central: CBCentralManager?
    private var peripheralManager: CBPeripheralManager?
    private var connectedPeripheral: CBPeripheral?
    private var inboundChar: CBCharacteristic?
    private var outboundChar: CBMutableCharacteristic?
    private var subscribedCentral: CBCentral?
    private var targetAdvertUUID: CBUUID?
    private var _mtu: Int = 20
    private var _ready = false

    public var mtu: Int {
        lock.lock()
        defer { lock.unlock() }
        return _mtu
    }

    public var isReady: Bool {
        lock.lock()
        defer { lock.unlock() }
        return _ready
    }

    /// Start advertising as GATT peripheral for `ceremony`.
    public func advertise(ceremony: Data) {
        lock.lock()
        targetAdvertUUID = CBUUID(nsuuid: BleBearerSpec.uuidFor(ceremony: ceremony))
        peripheralManager = CBPeripheralManager(delegate: self, queue: queue)
        lock.unlock()
    }

    /// Start scanning as GATT central for `ceremony`.
    public func seek(ceremony: Data) {
        lock.lock()
        targetAdvertUUID = CBUUID(nsuuid: BleBearerSpec.uuidFor(ceremony: ceremony))
        central = CBCentralManager(delegate: self, queue: queue)
        lock.unlock()
    }

    /// Stop advertising, scanning, and disconnect cleanly.
    public func close() {
        lock.lock()
        let pm = peripheralManager
        let cm = central
        let peer = connectedPeripheral
        peripheralManager = nil
        central = nil
        connectedPeripheral = nil
        inboundChar = nil
        outboundChar = nil
        subscribedCentral = nil
        _ready = false
        lock.unlock()

        pm?.stopAdvertising()
        pm?.removeAllServices()
        cm?.stopScan()
        if let peer { cm?.cancelPeripheralConnection(peer) }
    }

    public func send(_ packet: Data) -> Bool {
        lock.lock()
        let ready = _ready
        let peer = connectedPeripheral
        let inbound = inboundChar
        let pm = peripheralManager
        let outbound = outboundChar
        let sub = subscribedCentral
        lock.unlock()

        guard ready else { return false }
        if let peer, let inbound {
            peer.writeValue(packet, for: inbound, type: .withResponse)
            return true
        }
        if let pm, let outbound, let sub {
            return pm.updateValue(packet, for: outbound, onSubscribedCentrals: [sub])
        }
        return false
    }
}

extension BleBearer: CBPeripheralManagerDelegate {
    public func peripheralManagerDidUpdateState(_ peripheral: CBPeripheralManager) {
        guard peripheral.state == .poweredOn else { return }
        let serviceUUID = CBUUID(string: BleBearerSpec.serviceUUIDString)
        let inUUID = CBUUID(string: BleBearerSpec.inboundUUIDString)
        let outUUID = CBUUID(string: BleBearerSpec.outboundUUIDString)

        let inChar = CBMutableCharacteristic(
            type: inUUID,
            properties: [.write, .writeWithoutResponse],
            value: nil,
            permissions: [.writeable]
        )
        let outChar = CBMutableCharacteristic(
            type: outUUID,
            properties: [.notify],
            value: nil,
            permissions: [.readable]
        )
        let service = CBMutableService(type: serviceUUID, primary: true)
        service.characteristics = [inChar, outChar]

        lock.lock()
        outboundChar = outChar
        let advert = targetAdvertUUID ?? serviceUUID
        lock.unlock()

        peripheral.add(service)
        peripheral.startAdvertising([CBAdvertisementDataServiceUUIDsKey: [advert]])
    }

    public func peripheralManager(
        _ peripheral: CBPeripheralManager,
        central: CBCentral,
        didSubscribeTo characteristic: CBCharacteristic
    ) {
        lock.lock()
        subscribedCentral = central
        _mtu = max(20, central.maximumUpdateValueLength)
        _ready = true
        lock.unlock()
    }

    public func peripheralManager(
        _ peripheral: CBPeripheralManager,
        didReceiveWrite requests: [CBATTRequest]
    ) {
        for req in requests {
            if let value = req.value {
                _ = reassembly.take(value)
            }
            peripheral.respond(to: req, withResult: .success)
        }
    }
}

extension BleBearer: CBCentralManagerDelegate, CBPeripheralDelegate {
    public func centralManagerDidUpdateState(_ central: CBCentralManager) {
        guard central.state == .poweredOn else { return }
        lock.lock()
        let advert = targetAdvertUUID ?? CBUUID(string: BleBearerSpec.serviceUUIDString)
        lock.unlock()
        central.scanForPeripherals(withServices: [advert], options: nil)
    }

    public func centralManager(
        _ central: CBCentralManager,
        didDiscover peripheral: CBPeripheral,
        advertisementData: [String: Any],
        rssi RSSI: NSNumber
    ) {
        central.stopScan()
        lock.lock()
        connectedPeripheral = peripheral
        lock.unlock()
        peripheral.delegate = self
        central.connect(peripheral, options: nil)
    }

    public func centralManager(_ central: CBCentralManager, didConnect peripheral: CBPeripheral) {
        peripheral.discoverServices([CBUUID(string: BleBearerSpec.serviceUUIDString)])
    }

    public func peripheral(_ peripheral: CBPeripheral, didDiscoverServices error: Error?) {
        guard error == nil, let services = peripheral.services else { return }
        let inUUID = CBUUID(string: BleBearerSpec.inboundUUIDString)
        let outUUID = CBUUID(string: BleBearerSpec.outboundUUIDString)
        for s in services {
            peripheral.discoverCharacteristics([inUUID, outUUID], for: s)
        }
    }

    public func peripheral(
        _ peripheral: CBPeripheral,
        didDiscoverCharacteristicsFor service: CBService,
        error: Error?
    ) {
        guard error == nil, let chars = service.characteristics else { return }
        let inUUID = CBUUID(string: BleBearerSpec.inboundUUIDString)
        let outUUID = CBUUID(string: BleBearerSpec.outboundUUIDString)
        for c in chars {
            if c.uuid == inUUID {
                lock.lock()
                inboundChar = c
                _mtu = max(20, peripheral.maximumWriteValueLength(for: .withResponse))
                lock.unlock()
            } else if c.uuid == outUUID {
                peripheral.setNotifyValue(true, for: c)
            }
        }
    }

    public func peripheral(
        _ peripheral: CBPeripheral,
        didUpdateNotificationStateFor characteristic: CBCharacteristic,
        error: Error?
    ) {
        guard error == nil, characteristic.isNotifying else { return }
        lock.lock()
        _ready = true
        lock.unlock()
    }

    public func peripheral(
        _ peripheral: CBPeripheral,
        didUpdateValueFor characteristic: CBCharacteristic,
        error: Error?
    ) {
        guard error == nil, let data = characteristic.value else { return }
        _ = reassembly.take(data)
    }
}
#endif
